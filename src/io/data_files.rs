// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds and joins the data files that a volume header lists.
//!
//! Nearly Raw Raster Data (NRRD) and MetaImage headers can list such files.

use std::path::{Component, Path};

use crate::volume::malformed;
use crate::volume::{Volume, VolumeError, VolumeResult, VoxelType};

/// Returns how many leading axes of the volume each data file holds.
///
/// # Forms of the source
///
/// `source` is the header field that lists the data files. It has one of three forms:
///
/// - `LIST`, with the file names on the next lines. The number of axes can follow it, as in
///   `LIST 2` or `LIST 2D`.
/// - an NRRD pattern with its first index, last index and step. The number of axes can follow the
///   step.
/// - the name of one file, which holds all axes
///
/// In the first two forms, a missing or invalid number gives all axes but the last.
pub(crate) fn axes_per_file(source: &str, dims: &[usize]) -> usize {
    let words: Vec<&str> = source.split_whitespace().collect();
    let axes = if source.starts_with("LIST") {
        words.get(1)
    } else if words.len() >= 4 && is_pattern(words[0]) {
        words.get(4)
    } else {
        return dims.len();
    };
    axes.and_then(|axes| axes.trim_end_matches('D').parse().ok())
        .filter(|axes| (1..=dims.len()).contains(axes))
        .unwrap_or(dims.len() - 1)
}

/// Returns the number of files that hold `dims` voxels when each file holds `file_dims`.
pub(crate) fn data_file_count(dims: &[usize], file_dims: &[usize]) -> VolumeResult<usize> {
    let count = Volume::voxel_count(dims)?.checked_div(Volume::voxel_count(file_dims)?);
    Ok(count.unwrap_or(0))
}

/// Returns the voxels at the end of one data file, without the file's own header.
pub(crate) fn last_voxels<'a>(
    bytes: &'a [u8],
    file_dims: &[usize],
    voxel_type: VoxelType,
) -> VolumeResult<&'a [u8]> {
    let wanted = Volume::byte_count(file_dims, voxel_type)?;
    Ok(&bytes[bytes.len().saturating_sub(wanted)..])
}

/// Joins the voxels of data files that hold `file_dims` voxels each.
///
/// `decode` must return the voxels of one file and ignore the bytes after them.
pub(crate) fn join_data_files(
    files: &[Vec<u8>],
    dims: &[usize],
    file_dims: &[usize],
    decode: impl Fn(&[u8]) -> VolumeResult<Vec<u8>>,
) -> VolumeResult<Vec<u8>> {
    let count = data_file_count(dims, file_dims)?;
    if files.len() < count {
        return Err(malformed(format!(
            "the header lists {} data files, but {dims:?} voxels need {count}",
            files.len()
        )));
    }
    if let ([file, ..], 1) = (files, count) {
        return decode(file);
    }
    let mut data = Vec::new();
    for file in &files[..count] {
        data.extend(decode(file)?);
    }
    Ok(data)
}

/// Reads a data file from the folder that holds the header.
///
/// Rejects absolute paths, `..` folders and symbolic links that lead outside that folder.
pub(crate) fn read_data_file(header: &Path, name: &str) -> VolumeResult<Vec<u8>> {
    let relative = Path::new(name);
    if relative
        .components()
        .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err(malformed(format!(
            "data file {name:?} is an absolute path or has a `..` folder in it"
        )));
    }
    let folder = header
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // `std::fs::read` follows a symbolic link out of the folder. A cap-std folder handle rejects
    // it.
    let directory = cap_std::fs::Dir::open_ambient_dir(folder, cap_std::ambient_authority())
        .map_err(|source| VolumeError::Io {
            path: folder.to_path_buf(),
            source,
        })?;
    directory.read(relative).map_err(|source| VolumeError::Io {
        path: folder.join(relative),
        source,
    })
}

/// Maximum width of the number in a data file name.
///
/// ext4 limits a whole file name to 255 bytes.
const MAX_NAME_DIGITS: usize = 255;

/// Returns whether the text has a number placeholder such as `%d` or `%03d`.
pub(crate) fn is_pattern(text: &str) -> bool {
    text.split_once('%')
        .and_then(|(_, rest)| rest.split_once('d'))
        .is_some_and(|(width, _)| width.is_empty() || width.parse::<usize>().is_ok())
}

/// Lists the file names of a pattern such as `slice%03d.raw` for the numbers from `min` to `max`.
///
/// A negative `step` counts down. A step of 0 or away from `max` is an error. The iterator is lazy,
/// so the first missing file ends a huge range.
pub(crate) fn pattern_names(
    pattern: &str,
    [min, max, step]: [i64; 3],
) -> VolumeResult<impl Iterator<Item = String>> {
    if step == 0 || (step > 0 && min > max) || (step < 0 && min < max) {
        return Err(malformed(format!(
            "data file pattern {min} {max} {step} does not end"
        )));
    }
    let bad_pattern = || malformed(format!("data file pattern {pattern:?} is malformed"));
    let (before, rest) = pattern.split_once('%').unwrap_or_default();
    let digits_end = rest.find('d').ok_or_else(bad_pattern)?;
    let width_text = &rest[..digits_end];
    let width: usize = if width_text.is_empty() {
        0
    } else {
        width_text
            .parse()
            .ok()
            .filter(|&width| width <= MAX_NAME_DIGITS)
            .ok_or_else(bad_pattern)?
    };
    let zero = width_text.starts_with('0');
    let (before, after) = (before.to_owned(), rest[digits_end + 1..].to_owned());
    let indices = std::iter::successors(Some(min), move |index| {
        index
            .checked_add(step)
            .filter(|&next| if step > 0 { next <= max } else { next >= max })
    });
    Ok(indices.map(move |index| {
        let number = if zero {
            format!("{index:0width$}")
        } else {
            format!("{index:width$}")
        };
        format!("{before}{number}{after}")
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_data_file_symlink_cannot_leave_the_header_folder() {
        let root = tempfile::tempdir().expect("temporary folder").keep();
        let folder = root.join("inside");
        std::fs::create_dir(&folder).expect("header folder");
        let outside = root.join("outside.raw");
        std::fs::write(&outside, b"outside").expect("outside file");
        std::os::unix::fs::symlink(&outside, folder.join("scan.raw")).expect("symlink");
        assert!(read_data_file(&folder.join("scan.nhdr"), "scan.raw").is_err());
    }

    #[test]
    fn a_data_file_outside_the_header_folder_is_rejected() {
        let folder = tempfile::tempdir().expect("temporary folder").keep();
        let header = folder.as_path().join("inner").join("scan.nhdr");
        std::fs::create_dir_all(header.parent().expect("parent")).expect("inner folder");
        std::fs::write(folder.as_path().join("secret.raw"), b"secret").expect("outside file");
        std::fs::write(folder.as_path().join("inner").join("scan.raw"), b"voxels")
            .expect("inside file");
        assert_eq!(
            read_data_file(&header, "scan.raw").expect("inside"),
            b"voxels"
        );
        for name in [
            "../secret.raw",
            folder.as_path().join("secret.raw").to_str().expect("utf-8"),
        ] {
            assert!(
                matches!(
                    read_data_file(&header, name),
                    Err(VolumeError::Malformed(_))
                ),
                "{name} was read"
            );
        }
    }
}
