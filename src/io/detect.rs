// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::read_bytes;
use crate::{Volume, VolumeError, VolumeResult, metaimage, mgh, nifti, nrrd};
use std::path::Path;

/// Reads a brain imaging volume in one of four file formats.
///
/// # Formats
///
/// The file can be in one of these formats:
///
/// - Neuroimaging Informatics Technology Initiative (NIfTI)
/// - Massachusetts General Hospital (MGH)
/// - Nearly Raw Raster Data (NRRD)
/// - MetaImage
///
/// The first bytes identify NIfTI and NRRD files. The extensions `.mgh`, `.mgz`, `.mha` and `.mhd`
/// identify the other formats. Each format can be gzip-compressed, but the name of an MGH or
/// MetaImage file must still end in one of these extensions, unlike `scan.mgh.gz`.
///
/// The extension can be in upper or lower case. The function checks these extensions before the
/// NIfTI header, so the name of a NIfTI file must not end in one of them.
///
/// # Examples
///
/// Read a scan with two time points and decode it with [`Volume::values`]:
///
/// ```
/// use neuroimg::volume::{self, VoxelType};
///
/// let scan = volume::read("test_data/vendor/volume/nibabel/example4d.nii.gz")?;
/// assert_eq!(scan.dims, [128, 96, 24, 2]);
/// assert_eq!(scan.voxel_type, VoxelType::I16);
///
/// let values = scan.values()?;
/// assert_eq!(values.len(), 128 * 96 * 24 * 2);
/// assert_eq!(values.into_iter().fold(0.0, f64::max), 1162.0);
/// # Ok::<(), volume::VolumeError>(())
/// ```
///
/// # Files and memory
///
/// The function loads and decompresses the whole file in memory, without a size limit. For a NIfTI
/// `.hdr` file, it also loads the `.img` or `.img.gz` file beside it.
///
/// For an NRRD or MetaImage header, it also loads the data files that the header lists. They must
/// be in the header's folder or below it.
///
/// # Errors
///
/// Returns [`VolumeError::Io`] when the file, its `.img` file or a data file cannot be read. A data
/// file cannot be read through a symbolic link that leads outside the header's folder or has an
/// absolute target.
///
/// Returns [`VolumeError::Malformed`] when:
///
/// - compressed data does not decompress
/// - the file ends before its header does
/// - a header field is missing or malformed
/// - an MGH, NRRD or MetaImage axis has no voxels, or the first axis of a NIfTI volume has none
/// - an NRRD or MetaImage header has more than 16 axes
/// - an NRRD byte skip or a MetaImage `HeaderSize` is -1, but the voxels are uncompressed text
/// - the file or one of its data files holds fewer voxels than the header states
/// - the header lists too few data files, or an NRRD header lists too many
/// - the data files of an NRRD header cannot split the last axis evenly
/// - an NRRD field is repeated, or does not have one value for each axis
/// - ASCII or hexadecimal voxel data holds text that is not a value of the voxel type
/// - a data file name is an absolute path or has a `..` folder in it
/// - the header of a NIfTI `.hdr`/`.img` pair is not named `.hdr` or `.hdr.gz`
///
/// Returns [`VolumeError::Unsupported`] when:
///
/// - the file is in none of the four formats, such as an Analyze 7.5 image
/// - the NRRD version is above 5
/// - the voxel type or the NRRD encoding is not decoded
/// - MetaImage voxels have more than one channel
pub fn read(path: impl AsRef<Path>) -> VolumeResult<Volume> {
    let path = path.as_ref();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let bytes = read_bytes(path)?;
    if bytes.starts_with(b"NRRD") {
        return nrrd::decode(path, &bytes);
    }
    if name.ends_with(".mha") || name.ends_with(".mhd") {
        return metaimage::decode(path, &bytes);
    }
    if name.ends_with(".mgh") || name.ends_with(".mgz") {
        return mgh::decode(&bytes);
    }
    if let Some(result) = nifti::try_decode(path, &bytes) {
        return result;
    }
    let hint = if name.ends_with(".img") || name.ends_with(".img.gz") {
        ". To read an image that has a separate header, open its .hdr file"
    } else {
        ""
    };
    Err(VolumeError::Unsupported(format!(
        "{} is not a NIfTI, MGH, NRRD or MetaImage file{hint}",
        path.display()
    )))
}
