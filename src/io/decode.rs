// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::volume::malformed;
use crate::volume::{Geometry, Volume, VolumeError, VolumeResult, VoxelType};

/// Maximum number of axes. The Teem format definition requires readers to handle only 16.
const MAX_AXES: usize = 16;

/// The byte order of the numbers in a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ByteOrder {
    Little,
    Big,
}

/// Returns the voxels that `dims` calls for in little-endian byte order.
///
/// Ignores bytes past the last voxel.
pub(crate) fn decode_binary_voxels(
    bytes: &[u8],
    dims: &[usize],
    voxel_type: VoxelType,
    byte_order: ByteOrder,
) -> VolumeResult<Vec<u8>> {
    let wanted = Volume::byte_count(dims, voxel_type)?;
    if bytes.len() < wanted {
        return Err(malformed(format!(
            "the file holds {} bytes of voxels, but {dims:?} {} voxels need {wanted}",
            bytes.len(),
            voxel_type.name()
        )));
    }
    let mut data = bytes[..wanted].to_vec();
    let component_size = voxel_type.component_size();
    if byte_order == ByteOrder::Big && component_size > 1 {
        data.chunks_exact_mut(component_size)
            .for_each(<[u8]>::reverse);
    }
    Ok(data)
}

/// Reads numbers at fixed offsets of a binary header.
pub(crate) struct HeaderReader<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) byte_order: ByteOrder,
}

impl HeaderReader<'_> {
    /// Returns the `N` bytes at `offset` in little-endian byte order.
    fn take<const N: usize>(&self, offset: usize) -> VolumeResult<[u8; N]> {
        let mut out = [0; N];
        let Some(slice) = self.bytes.get(offset..offset + N) else {
            return Err(malformed(format!(
                "the header ends before byte {}",
                offset + N
            )));
        };
        out.copy_from_slice(slice);
        if self.byte_order == ByteOrder::Big {
            out.reverse();
        }
        Ok(out)
    }

    pub(crate) fn i16(&self, offset: usize) -> VolumeResult<i16> {
        self.take(offset).map(i16::from_le_bytes)
    }

    pub(crate) fn i32(&self, offset: usize) -> VolumeResult<i32> {
        self.take(offset).map(i32::from_le_bytes)
    }

    pub(crate) fn i64(&self, offset: usize) -> VolumeResult<i64> {
        self.take(offset).map(i64::from_le_bytes)
    }

    /// Returns the 32-bit float at `offset`, widened to [`f64`].
    pub(crate) fn f32(&self, offset: usize) -> VolumeResult<f64> {
        self.take(offset)
            .map(|bytes| f64::from(f32::from_le_bytes(bytes)))
    }

    pub(crate) fn f64(&self, offset: usize) -> VolumeResult<f64> {
        self.take(offset).map(f64::from_le_bytes)
    }
}

/// Splits an affine matrix into an origin and unit directions for up to three axes.
pub(crate) fn geometry_from_affine(space: &str, affine: [[f64; 4]; 4], axes: usize) -> Geometry {
    let mut direction = Vec::new();
    for axis in 0..axes.min(3) {
        let column: Vec<f64> = affine.iter().take(3).map(|row| row[axis]).collect();
        let norm = column.iter().map(|value| value * value).sum::<f64>().sqrt();
        direction.push(
            column
                .iter()
                .map(|value| if norm > 0.0 { value / norm } else { *value })
                .collect(),
        );
    }
    Geometry {
        space: space.to_owned(),
        origin: (0..3).map(|row| affine[row][3]).collect(),
        direction,
        affine: Some(affine),
        reference: None,
    }
}

/// Returns the lines of a text header without line endings. They can hold any bytes.
pub(crate) fn byte_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split(|&byte| byte == b'\n').map(|line| {
        let end = line.iter().rposition(|&byte| byte != b'\r');
        &line[..end.map_or(0, |end| end + 1)]
    })
}

pub(crate) fn parse_numbers(text: &str, what: &str) -> VolumeResult<Vec<f64>> {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')'))
        .filter(|token| !token.is_empty())
        .map(|token| {
            token
                .parse::<f64>()
                .map_err(|_| malformed(format!("{what} holds {token:?}, which is not a number")))
        })
        .collect()
}

/// Reads the length of each axis from a text header field.
pub(crate) fn parse_dims(text: &str, what: &str) -> VolumeResult<Vec<usize>> {
    let dims: Vec<usize> = text
        .split_whitespace()
        .map(|token| {
            token.parse::<usize>().map_err(|_| {
                malformed(format!(
                    "{what} holds {token:?}, which is not a whole number of voxels"
                ))
            })
        })
        .collect::<VolumeResult<_>>()?;
    if dims.is_empty() {
        return Err(malformed(format!("{what} has no dimensions")));
    }
    if dims.len() > MAX_AXES {
        return Err(malformed(format!(
            "{what} has {} dimensions, but at most {MAX_AXES} are read",
            dims.len()
        )));
    }
    if dims.contains(&0) {
        return Err(malformed(format!("{what} holds a size of 0")));
    }
    Ok(dims)
}

/// Returns the integer that `token` states, or [`None`] if it is not a whole number.
fn parse_integer(token: &str, float_notation: bool) -> Option<i128> {
    let whole_float = || {
        let value: f64 = token.parse().ok()?;
        (float_notation && value.is_finite() && value.fract() == 0.0).then_some(value as i128)
    };
    token.parse().ok().or_else(whole_float)
}

/// Decodes ASCII numbers, separated by whitespace or commas, as little-endian voxels.
///
/// Ignores text after the last voxel. If `float_notation` is true, whole numbers such as `1e+06`
/// are valid integers.
pub(crate) fn decode_ascii_voxels(
    text: &[u8],
    dims: &[usize],
    voxel_type: VoxelType,
    float_notation: bool,
) -> VolumeResult<Vec<u8>> {
    let count = Volume::voxel_count(dims)?;
    // Text after the last value can hold any bytes.
    let text = String::from_utf8_lossy(text);
    // Each value takes at least one byte of text, which bounds the allocation.
    if count > text.len() {
        return Err(malformed(format!(
            "ASCII voxel data stops before {count} values"
        )));
    }
    let mut data = Vec::with_capacity(count * voxel_type.size());
    for token in text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|token| !token.is_empty())
        .take(count)
    {
        let bad = || {
            malformed(format!(
                "ASCII voxel data holds {token:?}, which is not a value of the type {}",
                voxel_type.name()
            ))
        };
        let integer = || parse_integer(token, float_notation).ok_or_else(bad);
        match voxel_type {
            VoxelType::U8 => data.push(u8::try_from(integer()?).map_err(|_| bad())?),
            VoxelType::I8 => {
                data.extend(i8::try_from(integer()?).map_err(|_| bad())?.to_le_bytes())
            }
            VoxelType::U16 => {
                data.extend(u16::try_from(integer()?).map_err(|_| bad())?.to_le_bytes())
            }
            VoxelType::I16 => {
                data.extend(i16::try_from(integer()?).map_err(|_| bad())?.to_le_bytes())
            }
            VoxelType::U32 => {
                data.extend(u32::try_from(integer()?).map_err(|_| bad())?.to_le_bytes())
            }
            VoxelType::I32 => {
                data.extend(i32::try_from(integer()?).map_err(|_| bad())?.to_le_bytes())
            }
            VoxelType::U64 => {
                data.extend(u64::try_from(integer()?).map_err(|_| bad())?.to_le_bytes())
            }
            VoxelType::I64 => {
                data.extend(i64::try_from(integer()?).map_err(|_| bad())?.to_le_bytes())
            }
            VoxelType::F32 => data.extend(token.parse::<f32>().map_err(|_| bad())?.to_le_bytes()),
            VoxelType::F64 => data.extend(token.parse::<f64>().map_err(|_| bad())?.to_le_bytes()),
            other => {
                return Err(VolumeError::Unsupported(format!(
                    "ASCII {} voxels are not decoded",
                    other.name()
                )));
            }
        }
    }
    if data.len() < count * voxel_type.size() {
        return Err(malformed(format!(
            "ASCII voxel data stops before {count} values"
        )));
    }
    Ok(data)
}
