// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;

use crate::io::compression::{decompress_bzip2, decompress_gzip};
use crate::io::data_files::{
    axes_per_file, data_file_count, is_pattern, join_data_files, last_voxels, pattern_names,
    read_data_file,
};
use crate::io::decode::{
    ByteOrder, byte_lines, decode_ascii_voxels, decode_binary_voxels, parse_dims, parse_numbers,
};
use crate::io::header_text::{MAX_SCAN_BYTES, find_strings, read_free_text_field};
use crate::volume::malformed;
use crate::volume::{Format, Geometry, HeaderReport, Volume, VolumeError, VolumeResult, VoxelType};

fn parse_voxel_type(name: &str) -> VolumeResult<VoxelType> {
    Ok(match name {
        "signed char" | "int8" | "int8_t" => VoxelType::I8,
        "uchar" | "unsigned char" | "uint8" | "uint8_t" => VoxelType::U8,
        "short" | "short int" | "signed short" | "signed short int" | "int16" | "int16_t" => {
            VoxelType::I16
        }
        "ushort" | "unsigned short" | "unsigned short int" | "uint16" | "uint16_t" => {
            VoxelType::U16
        }
        "int" | "signed int" | "int32" | "int32_t" => VoxelType::I32,
        "uint" | "unsigned int" | "uint32" | "uint32_t" => VoxelType::U32,
        "longlong"
        | "long long"
        | "long long int"
        | "signed long long"
        | "signed long long int"
        | "int64"
        | "int64_t" => VoxelType::I64,
        "ulonglong" | "unsigned long long" | "unsigned long long int" | "uint64" | "uint64_t" => {
            VoxelType::U64
        }
        "float" => VoxelType::F32,
        "double" => VoxelType::F64,
        other => {
            return Err(VolumeError::Unsupported(format!(
                "NRRD type {other:?} is not decoded"
            )));
        }
    })
}

/// Returns whether a field holds free text, which can include the `:=` of a key/value pair.
fn is_text_field(name: &str) -> bool {
    matches!(
        name.replace(' ', "").to_lowercase().as_str(),
        "content" | "labels" | "units" | "sampleunits" | "spaceunits" | "datafile"
    )
}

/// Returns the bytes after the first `separator` in a header line.
fn bytes_after<'a>(line: &'a [u8], separator: &[u8; 2]) -> &'a [u8] {
    line.windows(2)
        .position(|pair| pair == separator)
        .map_or(&[], |start| &line[start + 2..])
}

/// Decodes the `\n` and `\\` of a key or value.
fn unescape(text: &str) -> String {
    let parts: Vec<String> = text
        .split("\\\\")
        .map(|part| part.replace("\\n", "\n"))
        .collect();
    parts.join("\\")
}

/// Reads a Nearly Raw Raster Data (NRRD) volume with embedded or detached voxels.
///
/// For automatic format detection, use [`crate::volume::read`].
///
/// # Geometry and byte order
///
/// Without `space directions`, the reader uses `axis mins`, `axis maxs`, `centers`
/// and `kinds` for geometry. An axis without a spatial direction has an empty
/// direction vector. Multi-byte binary voxels require an `endian` field.
///
/// # Examples
///
/// ```
/// let image = neuroimg::nrrd::read("test_data/vendor/volume/pynrrd/BallBinary30x30x30.nrrd")?;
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

/// Resolves detached data files relative to `path`.
pub(crate) fn decode(path: &Path, bytes: &[u8]) -> VolumeResult<Volume> {
    if !bytes.starts_with(b"NRRD") {
        return Err(VolumeError::Unsupported("Missing NRRD signature".into()));
    }
    // The header ends at the first empty line. Attached data starts after it.
    let mut header_end = bytes.len();
    let mut data_start = None;
    let mut line_start = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' {
            let line = &bytes[line_start..index];
            if line.is_empty() || line == b"\r" {
                header_end = line_start;
                data_start = Some(index + 1);
                break;
            }
            line_start = index + 1;
        }
    }

    let mut header = HeaderReport::default();
    let mut header_entries: Vec<(String, String)> = Vec::new();
    let mut lines = byte_lines(&bytes[..header_end]);
    // The Teem format definition describes versions 1 to 5.
    let version = String::from_utf8_lossy(&lines.next().unwrap_or_default()[4..]).into_owned();
    if version
        .trim()
        .parse::<u32>()
        .is_ok_and(|version| version > 5)
    {
        return Err(VolumeError::Unsupported(format!(
            "NRRD version {version} is not supported"
        )));
    }
    let mut list_files: Vec<String> = Vec::new();
    let mut names_seen = std::collections::HashSet::new();
    while let Some(raw) = lines.next() {
        let line = String::from_utf8_lossy(raw);
        let pair = line.split_once(":=").filter(|_| {
            line.split_once(": ")
                .is_none_or(|(name, _)| !is_text_field(name))
        });
        if let Some(comment) = raw.strip_prefix(b"#") {
            header
                .text
                .push(read_free_text_field("comment", comment.trim_ascii()));
        } else if let Some((key, value)) = pair {
            header
                .text
                .push(read_free_text_field(key, bytes_after(raw, b":=")));
            header.fields.push((unescape(key), unescape(value)));
        } else if let Some((key, value)) = line.split_once(": ") {
            let key = key.trim().to_lowercase();
            let canonical_name = key.replace(' ', "").replace("centerings", "centers");
            let is_data_file = canonical_name == "datafile";
            if !names_seen.insert(canonical_name) {
                return Err(malformed(format!("the NRRD header repeats {key:?}")));
            }
            if key == "content" {
                header
                    .text
                    .push(read_free_text_field("content", bytes_after(raw, b": ")));
            }
            if is_data_file && value.trim_start().starts_with("LIST") {
                list_files.extend(
                    lines
                        .by_ref()
                        .map(|name| String::from_utf8_lossy(name).into_owned()),
                );
            }
            header.fields.push((key.clone(), value.to_owned()));
            header_entries.push((key, value.trim().to_owned()));
        } else if !line.trim().is_empty() {
            header.notes.push(format!(
                "Header line {line:?} is not a field, a key/value pair or a comment."
            ));
        }
    }
    let scanned = header_end.min(MAX_SCAN_BYTES);
    header.strings = find_strings(bytes, scanned);
    let field = |name: &str| {
        header_entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let field_by_either_name = |name: &str, alias: &str| field(name).or_else(|| field(alias));
    let required =
        |name: &str| field(name).ok_or_else(|| malformed(format!("the NRRD header has no {name}")));

    let voxel_type = parse_voxel_type(&required("type")?.to_lowercase())?;
    let dims = parse_dims(required("sizes")?, "sizes")?;
    let dimension = required("dimension")?;
    if dimension.parse() != Ok(dims.len()) {
        return Err(malformed(format!(
            "the NRRD dimension is {dimension}, but sizes has {} values",
            dims.len()
        )));
    }
    let encoding = required("encoding")?.to_lowercase();
    let byte_order = match field("endian").map(str::to_lowercase).as_deref() {
        Some("big") => ByteOrder::Big,
        Some("little") => ByteOrder::Little,
        // Text and single bytes have no byte order.
        _ if voxel_type.size() == 1 || matches!(encoding.as_str(), "txt" | "text" | "ascii") => {
            ByteOrder::Little
        }
        Some(other) => {
            return Err(malformed(format!(
                "endian is {other:?}, but must be little or big"
            )));
        }
        None => return Err(malformed("the NRRD header has no endian")),
    };
    let line_skip: usize =
        field_by_either_name("line skip", "lineskip").map_or(Ok(0), |value| {
            value.parse().map_err(|_| {
                malformed(format!(
                    "line skip is {value:?}, which is not a whole number of lines"
                ))
            })
        })?;
    let byte_skip: i64 = field_by_either_name("byte skip", "byteskip").map_or(Ok(0), |value| {
        value.parse().map_err(|_| {
            malformed(format!(
                "byte skip is {value:?}, which is not a whole number"
            ))
        })
    })?;
    // The format page allows a byte skip of -1 for raw data only. In compressed raw data, the
    // voxels are also the last bytes.
    if byte_skip == -1 && matches!(encoding.as_str(), "txt" | "text" | "ascii" | "hex") {
        return Err(malformed(format!(
            "byte skip -1 does not apply to {encoding} data"
        )));
    }

    let source = field_by_either_name("data file", "datafile");
    let chunks: Vec<Vec<u8>> = match source {
        None => {
            let start = data_start.ok_or_else(|| malformed("the NRRD file has no data"))?;
            vec![bytes[start..].to_vec()]
        }
        Some(value) if value.starts_with("LIST") => list_files
            .iter()
            .filter(|name| !name.trim().is_empty())
            .map(|name| read_data_file(path, name.trim()))
            .collect::<VolumeResult<_>>()?,
        Some(value) => {
            let parts: Vec<&str> = value.split_whitespace().collect();
            if parts.len() >= 4 && is_pattern(parts[0]) {
                let number = |text: &str| {
                    text.parse().map_err(|_| {
                        malformed(format!(
                            "data file pattern holds {text:?}, which is not a whole number"
                        ))
                    })
                };
                let range = [number(parts[1])?, number(parts[2])?, number(parts[3])?];
                pattern_names(parts[0], range)?
                    .map(|name| read_data_file(path, &name))
                    .collect::<VolumeResult<_>>()?
            } else {
                vec![read_data_file(path, value)?]
            }
        }
    };

    // When each file holds every axis, the files split the last axis evenly.
    let mut file_dims = dims.clone();
    file_dims.truncate(source.map_or(dims.len(), |source| axes_per_file(source, &dims)));
    if file_dims.len() == dims.len()
        && let Some(last) = file_dims.last_mut()
    {
        let count = chunks.len().max(1);
        if !last.is_multiple_of(count) {
            return Err(malformed(format!(
                "{count} data files cannot split an axis of length {last}"
            )));
        }
        *last /= count;
    }
    let expected = data_file_count(&dims, &file_dims)?;
    if chunks.len() > expected {
        return Err(malformed(format!(
            "the header lists {} data files, but {dims:?} voxels need {expected}",
            chunks.len()
        )));
    }

    // The format page says that a byte skip of -1, which is for raw data, makes the line skip moot.
    let line_skip = if byte_skip == -1 && encoding == "raw" {
        0
    } else {
        line_skip
    };

    // Skip lines before decompression and bytes after it, then join the files.
    let mut files = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let chunk = skip_lines(&chunk, line_skip)?;
        let decoded = match encoding.as_str() {
            "raw" | "txt" | "text" | "ascii" | "hex" => chunk.to_vec(),
            "gz" | "gzip" => decompress_gzip(chunk)?,
            "bz2" | "bzip2" => decompress_bzip2(chunk)?,
            other => {
                return Err(VolumeError::Unsupported(format!(
                    "NRRD encoding {other:?} is not decoded"
                )));
            }
        };
        // A byte skip of -1 means that the voxels are the last bytes of each file.
        let skipped = if byte_skip == -1 {
            last_voxels(&decoded, &file_dims, voxel_type)?.to_vec()
        } else {
            let skip = usize::try_from(byte_skip)
                .map_err(|_| malformed(format!("byte skip {byte_skip} is below -1")))?;
            decoded.get(skip..).unwrap_or_default().to_vec()
        };
        files.push(skipped);
    }
    let data = join_data_files(&files, &dims, &file_dims, |file| match encoding.as_str() {
        "txt" | "text" | "ascii" => decode_ascii_voxels(file, &file_dims, voxel_type, false),
        "hex" => {
            let wanted = Volume::byte_count(&file_dims, voxel_type)?;
            decode_binary_voxels(
                &decode_hex(file, wanted)?,
                &file_dims,
                voxel_type,
                byte_order,
            )
        }
        _ => decode_binary_voxels(file, &file_dims, voxel_type, byte_order),
    })?;

    let (spacing, geometry) = parse_geometry(field_by_either_name, &dims)?;
    for (name, alias) in [("space units", "spaceunits"), ("units", "units")] {
        if let Some(units) = field_by_either_name(name, alias)
            && units
                .split(['"', ' '])
                .any(|unit| !matches!(unit, "" | "mm" | "millimeter" | "millimeters" | "s" | "???"))
        {
            header.notes.push(format!("The {name} are {units}."));
        }
    }
    Ok(Volume {
        format: Format::Nrrd,
        dims,
        spacing,
        voxel_type,
        scale: None,
        geometry,
        header,
        data,
    })
}

/// Drops the first `lines` lines of a data file.
fn skip_lines(bytes: &[u8], lines: usize) -> VolumeResult<&[u8]> {
    let mut start = 0;
    for _ in 0..lines {
        let end = bytes[start..]
            .iter()
            .position(|&byte| byte == b'\n')
            .ok_or_else(|| malformed(format!("line skip {lines} runs past the end of the data")))?;
        start += end + 1;
    }
    Ok(&bytes[start..])
}

/// Decodes up to `count` pairs of hex digits, ignoring whitespace.
fn decode_hex(text: &[u8], count: usize) -> VolumeResult<Vec<u8>> {
    let digits: Vec<u8> = text
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
        .take(count.saturating_mul(2))
        .collect();
    digits
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .filter(|pair| pair.len() == 2 && !pair.starts_with('+'))
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| malformed("hex voxel data holds a byte that is not two hex digits"))
        })
        .collect()
}

/// Reads the spacing and geometry from the space fields, or from the fields for each axis.
///
/// `field` returns the value of a header field that has two names.
fn parse_geometry<'a>(
    field: impl Fn(&str, &str) -> Option<&'a str>,
    dims: &[usize],
) -> VolumeResult<(Vec<f64>, Geometry)> {
    let axes = dims.len();
    let words = |name: &str, alias: &str| match field(name, alias) {
        None => Ok(vec![""; axes]),
        Some(text) => {
            let words: Vec<&str> = text.split_whitespace().collect();
            if words.len() == axes {
                Ok(words)
            } else {
                Err(malformed(format!(
                    "{name} has {} values for {axes} axes",
                    words.len()
                )))
            }
        }
    };
    let mut geometry = Geometry {
        space: field("space", "space").unwrap_or_default().to_owned(),
        ..Geometry::default()
    };
    let vectors = field("space directions", "spacedirections")
        .map(|text| parse_directions(text, axes))
        .transpose()?;

    // The limits of an axis that is centered on nodes are at the centers of its outer voxels.
    // Other limits are at the outer edges of these voxels. Text that is not a number states no
    // limit.
    let mins = words("axis mins", "axismins")?;
    let maxs = words("axis maxs", "axismaxs")?;
    let centers = words("centers", "centerings")?;
    let spacings = words("spacings", "spacings")?;
    let mut spacing = Vec::with_capacity(axes);
    for (axis, &size) in dims.iter().enumerate() {
        let min = mins[axis].parse().unwrap_or(f64::NAN);
        let max = maxs[axis].parse().unwrap_or(f64::NAN);
        let on_nodes = centers[axis].eq_ignore_ascii_case("node");
        let steps = if on_nodes {
            size as f64 - 1.0
        } else {
            size as f64
        };
        let stated = match spacings[axis] {
            "" => None,
            // Microsoft's C runtime prints NaN as words such as `-nan(ind)`, which `f64::from_str`
            // rejects.
            text if text.to_ascii_lowercase().contains("nan") => Some(f64::NAN),
            text => Some(text.parse::<f64>().map_err(|_| {
                malformed(format!("spacings holds {text:?}, which is not a number"))
            })?),
        };
        let step = stated
            .filter(|value| !value.is_nan())
            .or(Some((max - min) / steps).filter(|step| step.is_finite() && *step != 0.0));
        geometry.origin.push(if on_nodes {
            min
        } else {
            min + step.unwrap_or(f64::NAN) / 2.0
        });
        spacing.push(match vectors.as_ref().map(|vectors| &vectors[axis][..]) {
            None => step.or(stated).unwrap_or(1.0),
            Some([]) => step.unwrap_or(1.0),
            Some(vector) => vector.iter().map(|value| value * value).sum::<f64>().sqrt(),
        });
    }

    // Without vectors, the axes point along the axes of the space, except those that are not
    // spatial.
    let kinds = words("kinds", "kinds")?;
    // In `kinds`, `none` and `???` mean that the kind is unknown, so the axis counts as spatial.
    let is_spatial = |axis: usize| {
        matches!(
            kinds[axis].to_lowercase().as_str(),
            "" | "domain" | "space" | "none" | "???"
        )
    };
    let spatial: Vec<usize> = (0..axes).filter(|&axis| is_spatial(axis)).collect();
    if let Some(vectors) = vectors {
        geometry.origin.clear();
        geometry.direction = vectors
            .into_iter()
            .zip(&spacing)
            .map(|(vector, &norm)| {
                let scale = if norm > 0.0 { norm } else { 1.0 };
                vector.into_iter().map(|value| value / scale).collect()
            })
            .collect();
    } else if spatial.len() < axes {
        geometry.origin = spatial.iter().map(|&axis| geometry.origin[axis]).collect();
        geometry.direction = (0..axes)
            .map(|axis| {
                let row = |&other: &usize| if other == axis { 1.0 } else { 0.0 };
                if is_spatial(axis) {
                    spatial.iter().map(row).collect()
                } else {
                    Vec::new()
                }
            })
            .collect();
    }
    if !geometry.origin.iter().any(|position| position.is_finite()) {
        geometry.origin.clear();
    }
    if let Some(origin) = field("space origin", "spaceorigin")
        && !origin.eq_ignore_ascii_case("none")
    {
        geometry.origin = parse_numbers(origin, "space origin")?;
    }
    Ok((spacing, geometry))
}

/// Reads one vector for each axis. Each is `none` (not spatial) or in parentheses.
fn parse_directions(text: &str, axes: usize) -> VolumeResult<Vec<Vec<f64>>> {
    let mut vectors = Vec::with_capacity(axes);
    let mut rest = text.trim();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("none") {
            vectors.push(Vec::new());
            rest = after.trim_start();
        } else if let (Some(body), Some(end)) = (rest.strip_prefix('('), rest.find(')')) {
            vectors.push(parse_numbers(&body[..end - 1], "space directions")?);
            rest = rest[end + 1..].trim_start();
        } else {
            return Err(malformed(format!(
                "space directions holds {rest:?}, but each vector must be none or in parentheses"
            )));
        }
    }
    if vectors.len() != axes {
        return Err(malformed(format!(
            "space directions has {} vectors for {axes} axes",
            vectors.len()
        )));
    }
    Ok(vectors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_numbered_pattern_lists_every_file() {
        let names = |pattern: &str, range: [i64; 3]| -> Vec<String> {
            pattern_names(pattern, range).expect("pattern").collect()
        };
        assert_eq!(
            names("slice%03d.raw", [1, 3, 1]),
            ["slice001.raw", "slice002.raw", "slice003.raw"]
        );
        assert_eq!(names("s%d.raw", [4, 0, -2]), ["s4.raw", "s2.raw", "s0.raw"]);
        // The step past the last index does not fit in 64 bits.
        assert_eq!(
            names("s%d.raw", [i64::MAX - 1, i64::MAX, 1]),
            ["s9223372036854775806.raw", "s9223372036854775807.raw"]
        );
    }

    #[test]
    fn hex_data_ignores_whitespace() {
        assert_eq!(decode_hex(b"0a ff\n10", 3).expect("hex"), [10, 255, 16]);
    }

    #[test]
    fn line_skip_drops_whole_lines() {
        assert_eq!(skip_lines(b"one\ntwo\nrest", 2).expect("skip"), b"rest");
    }

    #[test]
    fn nonspatial_directions_retain_their_axis_positions() {
        let field = |name: &str, _: &str| match name {
            "space" => Some("LPS"),
            "space directions" => Some("none (2,0,0) (0,3,0) (0,0,4)"),
            "space origin" => Some("(10,20,30)"),
            _ => None,
        };
        let (spacing, geometry) = parse_geometry(field, &[5, 5, 5, 5]).unwrap();
        assert_eq!(spacing, [1., 2., 3., 4.]);
        assert_eq!(
            geometry.direction,
            vec![vec![], vec![1., 0., 0.], vec![0., 1., 0.], vec![0., 0., 1.]]
        );
        assert_eq!(geometry.origin, [10., 20., 30.]);
    }
}
