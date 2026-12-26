// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Decodes MetaImage headers and voxels using the conventions of the Insight Toolkit (ITK).

use std::path::Path;

use crate::io::compression::{decompress_gzip, decompress_zlib};
use crate::io::data_files::{
    axes_per_file, data_file_count, is_pattern, join_data_files, last_voxels, pattern_names,
    read_data_file,
};
use crate::io::decode::{
    ByteOrder, byte_lines, decode_ascii_voxels, decode_binary_voxels, parse_dims, parse_numbers,
};
use crate::io::header_text::{MAX_SCAN_BYTES, find_strings};
use crate::volume::malformed;
use crate::volume::{Format, Geometry, HeaderReport, Volume, VolumeError, VolumeResult, VoxelType};

fn parse_voxel_type(name: &str) -> VolumeResult<VoxelType> {
    Ok(match name {
        "MET_CHAR" => VoxelType::I8,
        "MET_UCHAR" => VoxelType::U8,
        "MET_SHORT" => VoxelType::I16,
        "MET_USHORT" => VoxelType::U16,
        // MetaIO stores MET_LONG and MET_ULONG in 4 bytes. SimpleITK 2.5.8 reads them this way.
        "MET_INT" | "MET_LONG" => VoxelType::I32,
        "MET_UINT" | "MET_ULONG" => VoxelType::U32,
        "MET_LONG_LONG" => VoxelType::I64,
        "MET_ULONG_LONG" => VoxelType::U64,
        "MET_FLOAT" => VoxelType::F32,
        "MET_DOUBLE" => VoxelType::F64,
        other => {
            return Err(VolumeError::Unsupported(format!(
                "MetaImage element type {other} is not decoded"
            )));
        }
    })
}

/// Splits a numbered `ElementDataFile` into its pattern and the first number, last number and step.
///
/// The pattern can hold spaces, and each number can be missing. The first number is then 1, and the
/// others give one file for each of `count` slices.
fn numbered_pattern(source: &str, count: usize) -> (String, [i64; 3]) {
    let words: Vec<&str> = source.split_whitespace().collect();
    let numbers: Vec<i64> = words
        .iter()
        .rev()
        .take(3)
        .map_while(|word| word.parse().ok())
        .collect();
    let pattern = words[..words.len() - numbers.len()].join(" ");
    let count = i64::try_from(count).unwrap_or(i64::MAX).max(1);
    let first = numbers.last().copied().unwrap_or(1);
    let range = match numbers[..] {
        [step, last, first] => [first, last, step],
        [last, first] => [first, last, (last.saturating_sub(first) / count).max(1)],
        _ => [first, first.saturating_add(count - 1), 1],
    };
    (pattern, range)
}

/// Reads a MetaImage volume from a file.
///
/// For automatic format detection, use [`crate::volume::read`].
///
/// # Header fields
///
/// For repeated fields, the last value counts. The reader uses `Origin` before
/// `Offset` or `Position`. For `LOCAL` data, `HeaderSize` counts bytes from the start
/// of the file.
///
/// # Examples
///
/// ```
/// let image = neuroimg::metaimage::read("test_data/vendor/volume/itk/BrainProtonDensity3Slices.mha")?;
/// assert!(!image.data.is_empty());
/// # Ok::<(), neuroimg::VolumeError>(())
/// ```
///
/// # Errors
///
/// Returns [`VolumeError::Io`] if a file cannot be read and [`VolumeError::Malformed`] for
/// invalid headers, compressed data or voxel counts. For unsupported formats or voxel types,
/// the reader returns [`VolumeError::Unsupported`]. See [`crate::volume::read`] for details.
pub fn read(path: impl AsRef<Path>) -> VolumeResult<Volume> {
    let path = path.as_ref();
    let bytes = crate::io::read_bytes(path)?;
    decode(path, &bytes)
}

/// Reads a decompressed MetaImage file and the data files it lists beside `path`.
pub(crate) fn decode(path: &Path, bytes: &[u8]) -> VolumeResult<Volume> {
    // ElementDataFile is the last header line. `LOCAL` data starts right after it.
    let mut header = HeaderReport::default();
    let mut header_entries: Vec<(String, String)> = Vec::new();
    let mut offset = 0;
    let mut list_files = Vec::new();
    while offset < bytes.len() {
        let end = bytes[offset..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(bytes.len(), |end| offset + end + 1);
        let line = String::from_utf8_lossy(&bytes[offset..end])
            .trim()
            .to_owned();
        offset = end;
        let Some((key, value)) = line.split_once(['=', ':']) else {
            if !line.is_empty() {
                header
                    .notes
                    .push(format!("Header line {line:?} is not a key = value pair."));
            }
            continue;
        };
        let (key, value) = (key.trim().to_owned(), value.trim().to_owned());
        header.fields.push((key.clone(), value.clone()));
        let last = key == "ElementDataFile";
        if last && value.starts_with("LIST") {
            list_files.extend(
                byte_lines(&bytes[offset..])
                    .map(|name| String::from_utf8_lossy(name).trim().to_owned())
                    .filter(|name| !name.is_empty()),
            );
            offset = bytes.len();
        }
        header_entries.push((key, value));
        if last {
            break;
        }
    }
    header.strings = find_strings(bytes, offset.min(MAX_SCAN_BYTES));
    // As in ITK, the last of the repeated fields counts.
    let get = |name: &str| {
        header_entries
            .iter()
            .rfind(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let required = |name: &str| {
        get(name).ok_or_else(|| malformed(format!("the MetaImage header has no {name}")))
    };
    // As in ITK, the first character decides.
    let flag = |name: &str| match get(name) {
        None => Ok(None),
        Some(value) => match value.bytes().next() {
            Some(b'T' | b't' | b'1') => Ok(Some(true)),
            Some(b'F' | b'f' | b'0') => Ok(Some(false)),
            _ => Err(malformed(format!(
                "{name} is {value:?}, but must start with T, F, 1 or 0"
            ))),
        },
    };

    let dims = parse_dims(required("DimSize")?, "DimSize")?;
    let declared_axes = required("NDims")?;
    if declared_axes.parse() != Ok(dims.len()) {
        return Err(malformed(format!(
            "NDims is {declared_axes:?}, but DimSize has {} values",
            dims.len()
        )));
    }
    let voxel_type = parse_voxel_type(required("ElementType")?)?;
    if get("ElementNumberOfChannels").is_some_and(|channels| channels != "1") {
        return Err(VolumeError::Unsupported(
            "MetaImage voxels with more than one channel are not decoded".into(),
        ));
    }
    let big_endian = flag("BinaryDataByteOrderMSB")?.or(flag("ElementByteOrderMSB")?);
    let byte_order = if big_endian.unwrap_or(false) {
        ByteOrder::Big
    } else {
        ByteOrder::Little
    };
    let compressed = flag("CompressedData")?.unwrap_or(false);
    let ascii = !flag("BinaryData")?.unwrap_or(true);
    let mut header_size: i64 = get("HeaderSize").map_or(Ok(0), |value| {
        value.parse().map_err(|_| {
            malformed(format!(
                "HeaderSize is {value:?}, which is not a whole number"
            ))
        })
    })?;
    // A size of -1 counts binary voxel bytes from the end of the file. Text has no fixed length.
    if ascii && !compressed && header_size == -1 {
        return Err(malformed("HeaderSize -1 does not apply to ASCII data"));
    }

    let source = required("ElementDataFile")?;
    let mut file_dims = &dims[..];
    let chunks: Vec<Vec<u8>> = if matches!(source, "LOCAL" | "Local" | "local") {
        // As in ITK, a positive `HeaderSize` counts from the start of the file.
        let start = match usize::try_from(header_size) {
            Ok(size) if size >= offset => size,
            Ok(1..) => {
                return Err(malformed(format!(
                    "HeaderSize is {header_size}, but the header has {offset} bytes"
                )));
            }
            _ => offset,
        };
        header_size = header_size.min(0);
        vec![bytes.get(start..).unwrap_or_default().to_vec()]
    } else if source.starts_with("LIST") {
        file_dims = &dims[..axes_per_file(source, &dims)];
        list_files
            .iter()
            // ITK ignores surplus names.
            .take(data_file_count(&dims, file_dims)?)
            .map(|name| read_data_file(path, name))
            .collect::<VolumeResult<_>>()?
    } else {
        match read_data_file(path, source) {
            // No file has this name, so it is a pattern with one file for each slice.
            Err(VolumeError::Io { source: error, .. })
                if error.kind() == std::io::ErrorKind::NotFound && is_pattern(source) =>
            {
                file_dims = &dims[..dims.len() - 1];
                let count = data_file_count(&dims, file_dims)?;
                let (pattern, range) = numbered_pattern(source, count);
                pattern_names(&pattern, range)?
                    .take(count)
                    .map(|name| read_data_file(path, &name))
                    .collect::<VolumeResult<_>>()?
            }
            file => vec![file?],
        }
    };

    let mut files = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let chunk = match header_size {
            // ITK reads a compressed file from its start.
            -1 if compressed => chunk,
            // A size of -1 means that the voxels are the last bytes of each file.
            -1 => last_voxels(&chunk, file_dims, voxel_type)?.to_vec(),
            skip => chunk
                .get(usize::try_from(skip).unwrap_or(usize::MAX)..)
                .unwrap_or_default()
                .to_vec(),
        };
        files.push(if !compressed {
            chunk
        } else if chunk.starts_with(&[0x1f, 0x8b]) {
            decompress_gzip(&chunk)?
        } else {
            decompress_zlib(&chunk)?
        });
    }
    let data = join_data_files(&files, &dims, file_dims, |file| {
        if ascii {
            // MetaIO writes integers with six significant digits, such as `1e+06`.
            decode_ascii_voxels(file, file_dims, voxel_type, true)
        } else {
            decode_binary_voxels(file, file_dims, voxel_type, byte_order)
        }
    })?;

    let axes = dims.len();
    let first_of = |names: &[&'static str]| {
        names
            .iter()
            .find_map(|name| get(name).map(|text| (*name, text)))
    };
    let spacing = match first_of(&["ElementSpacing", "ElementSize"]) {
        Some((name, text)) => parse_numbers(text, name)?,
        None => vec![1.0; axes],
    };
    let origin = match first_of(&["Origin", "Offset", "Position"]) {
        Some((name, text)) => parse_numbers(text, name)?,
        None => vec![0.0; axes],
    };
    let (matrix_name, matrix) = match first_of(&["TransformMatrix", "Rotation", "Orientation"]) {
        Some((name, text)) => (name, parse_numbers(text, name)?),
        None => (
            "TransformMatrix",
            (0..axes * axes)
                .map(|index| if index % (axes + 1) == 0 { 1.0 } else { 0.0 })
                .collect(),
        ),
    };
    if matrix.len() != axes * axes {
        return Err(malformed(format!(
            "{matrix_name} has {} values, but {axes} axes need {}",
            matrix.len(),
            axes * axes
        )));
    }
    // Row i of TransformMatrix is the direction of axis i, as ITK's MetaImageIO reads it.
    let direction = matrix.chunks(axes).map(<[f64]>::to_vec).collect();
    if let Some(orientation) = get("AnatomicalOrientation") {
        header.notes.push(format!(
            "AnatomicalOrientation is {orientation}. Positions are in ITK's LPS space."
        ));
    }
    if let Some(unit) = get("DistanceUnits").filter(|unit| !matches!(*unit, "mm" | "?")) {
        header
            .notes
            .push(format!("The spacing and positions are in {unit:?}."));
    }
    let geometry = Geometry {
        space: "LPS".into(),
        origin,
        direction,
        affine: None,
        reference: None,
    };
    Ok(Volume {
        format: Format::MetaImage,
        dims,
        spacing,
        voxel_type,
        scale: None,
        geometry,
        header,
        data,
    })
}
