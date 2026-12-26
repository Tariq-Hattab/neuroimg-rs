// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::io::decode::{ByteOrder, HeaderReader, decode_binary_voxels, geometry_from_affine};
use crate::io::header_text::{MAX_SCAN_BYTES, find_strings};
use crate::volume::malformed;
use crate::volume::{Format, HeaderReport, Volume, VolumeError, VolumeResult, VoxelType};
use std::path::Path;

/// Length of the header, and the offset of the first voxel.
const DATA_START: usize = 284;

/// Reads a FreeSurfer volume from a `.mgh` or `.mgz` file.
///
/// For automatic format detection, use [`crate::volume::read`].
///
/// # Geometry and timing
///
/// For multiple frames, the fourth spacing gives the repetition time in seconds,
/// or zero if absent. When `goodRASFlag` is unset, the reader uses the FreeSurfer
/// default of coronal slices with 1 mm voxels centered at the origin.
///
/// # Examples
///
/// ```
/// let image = neuroimg::mgh::read("test_data/vendor/volume/nibabel/test.mgz")?;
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
    decode(&bytes)
}

pub(crate) fn decode(bytes: &[u8]) -> VolumeResult<Volume> {
    if bytes.len() < DATA_START {
        return Err(malformed(format!(
            "the file is {} bytes, but an MGH header is {DATA_START}",
            bytes.len()
        )));
    }

    let reader = HeaderReader {
        bytes,
        byte_order: ByteOrder::Big,
    };
    let version = reader.i32(0)?;
    let size: Vec<i32> = (0..4)
        .map(|index| reader.i32(4 + index * 4))
        .collect::<VolumeResult<_>>()?;
    let kind = reader.i32(20)?;
    let voxel_type = match kind {
        0 => VoxelType::U8,
        1 => VoxelType::I32,
        3 => VoxelType::F32,
        4 => VoxelType::I16,
        // The format page omits this code. It is `MRI_USHRT` in FreeSurfer's `mri.h`.
        10 => VoxelType::U16,
        other => {
            return Err(VolumeError::Unsupported(format!(
                "MGH type {other} is not decoded"
            )));
        }
    };
    let mut dims = size
        .iter()
        .map(|&n| {
            usize::try_from(n)
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| malformed(format!("MGH dimension {n} is not positive")))
        })
        .collect::<VolumeResult<Vec<_>>>()?;
    // A volume with one frame has three axes.
    if dims[3] == 1 {
        dims.pop();
    }
    let good_ras = reader.i16(28)?;
    let delta: Vec<f64> = (0..3)
        .map(|index| reader.f32(30 + index * 4))
        .collect::<VolumeResult<_>>()?;
    let mdc: Vec<f64> = (0..9)
        .map(|index| reader.f32(42 + index * 4))
        .collect::<VolumeResult<_>>()?;
    let center: Vec<f64> = (0..3)
        .map(|index| reader.f32(78 + index * 4))
        .collect::<VolumeResult<_>>()?;
    let data = decode_binary_voxels(&bytes[DATA_START..], &dims, voxel_type, ByteOrder::Big)?;
    let data_end = DATA_START + data.len();

    let mut header = HeaderReport::default();
    let mut list = vec![
        ("version".to_owned(), version.to_string()),
        (
            "width / height / depth / nframes".to_owned(),
            format!("{size:?}"),
        ),
        ("type".to_owned(), format!("{kind} ({})", voxel_type.name())),
        ("dof".to_owned(), reader.i32(24)?.to_string()),
        ("goodRASFlag".to_owned(), good_ras.to_string()),
        ("delta".to_owned(), format!("{delta:?}")),
        ("Mdc".to_owned(), format!("{mdc:?}")),
        ("c_ras".to_owned(), format!("{center:?}")),
    ];
    let footer = HeaderReader {
        bytes: &bytes[data_end..],
        byte_order: ByteOrder::Big,
    };
    let scan_parameters: Vec<f64> = (0..5)
        .map_while(|index| footer.f32(index * 4).ok())
        .collect();
    for (name, value) in ["TR", "flip angle", "TE", "TI", "field of view"]
        .iter()
        .zip(&scan_parameters)
    {
        list.push(((*name).to_owned(), value.to_string()));
    }
    header.fields = list;

    // Without `goodRASFlag`, the format page gives
    // 1 mm voxels along left, inferior and anterior, with the center of the volume at 0.
    let (delta, mdc, center) = if good_ras > 0 {
        (delta, mdc, center)
    } else {
        header.notes.push(
            "goodRASFlag is not set, so the volume has FreeSurfer's default position: coronal \
             slices of 1 mm voxels, centered at 0."
                .into(),
        );
        (
            vec![1.0; 3],
            vec![-1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0],
            vec![0.0; 3],
        )
    };
    let mut spacing = delta.clone();
    if dims.len() == 4 {
        // The file stores the repetition time in milliseconds.
        spacing.push(scan_parameters.first().map_or(0.0, |time| time / 1000.0));
    }
    let mut affine = [
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for row in 0..3 {
        for column in 0..3 {
            affine[row][column] = mdc[column * 3 + row] * delta[column];
        }
        // The header stores the center of the volume. The matrix needs the first voxel.
        let shift: f64 = (0..3)
            .map(|column| affine[row][column] * size[column] as f64 / 2.0)
            .sum();
        affine[row][3] = center[row] - shift;
    }
    let geometry = geometry_from_affine("RAS", affine, 3);

    header.strings = find_strings(bytes, DATA_START);
    let tail = &bytes[data_end..bytes.len().min(data_end + MAX_SCAN_BYTES)];
    header
        .strings
        .extend(find_strings(tail, tail.len()).into_iter().map(|mut found| {
            found.offset += data_end as u64;
            found
        }));
    if bytes.len() > data_end {
        header.notes.push(format!(
            "The {} bytes after the voxels hold scan parameters and tags.",
            bytes.len() - data_end
        ));
    }
    if bytes.len() - data_end > MAX_SCAN_BYTES {
        header.notes.push(format!(
            "Only the first {MAX_SCAN_BYTES} bytes after the voxels were scanned."
        ));
    }
    Ok(Volume {
        format: Format::Mgh,
        dims,
        spacing,
        voxel_type,
        scale: None,
        geometry,
        header,
        data,
    })
}
