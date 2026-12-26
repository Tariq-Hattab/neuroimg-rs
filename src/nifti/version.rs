// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

/// The NIfTI version that [`write`](fn@super::write) produces.
///
/// Use [`Version::Two`] for axes longer than 32,767 voxels or for geometry in 64-bit precision.
///
/// # Examples
///
/// ```
/// use neuroimg::nifti::{self, Version};
/// use neuroimg::volume::Format;
///
/// let volume = neuroimg::read("test_data/vendor/volume/nibabel/test.mgz")?;
/// # let folder = tempfile::tempdir()?.keep();
/// // `folder` is the path of an existing folder.
/// let path = folder.join("copy.nii");
/// nifti::write(&path, &volume, Version::One)?;
///
/// assert_eq!(neuroimg::read(&path)?.format, Format::Nifti1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Version {
    /// NIfTI-1. Each axis holds at most 32,767 voxels, the limit of the 16-bit `dim` field in
    /// `nifti1.h`. The file stores spacing, scaling and the voxel-to-world matrix as 32-bit floats.
    One,
    /// NIfTI-2. The file stores axis lengths as 64-bit integers. It stores spacing, scaling and the
    /// voxel-to-world matrix as 64-bit floats.
    Two,
}
