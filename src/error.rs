// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Defines the error of the surface, matrix and volume-writing operations.
//!
//! These operations use three formats:
//!
//! - Connectivity Informatics Technology Initiative (CIFTI)
//! - Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI)
//! - Neuroimaging Informatics Technology Initiative (NIfTI)

use crate::VolumeError;

/// A failed operation on a volume, surface or CIFTI file.
///
/// # Examples
///
/// ```
/// use neuroimg::Error;
/// use neuroimg::cifti::DenseCifti;
///
/// let result = DenseCifti::open("missing.dscalar.nii");
/// assert!(matches!(result, Err(Error::Failed(_))));
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// An argument or a file is invalid, or a function in [`cifti`](crate::cifti),
    /// [`gifti`](crate::gifti) or [`nifti`](crate::nifti) could not read or write its file.
    ///
    /// The string is the message from this crate or from the linked format library.
    #[error("{0}")]
    Failed(String),
    /// A volume could not be read or created, or its voxels could not be decoded.
    ///
    /// In a function that returns [`Result`], `?` converts a [`VolumeError`] to this variant.
    #[error(transparent)]
    Volume(#[from] VolumeError),
}

/// The result of a function in [`cifti`](crate::cifti), [`gifti`](crate::gifti) or
/// [`nifti`](crate::nifti), with [`Error`] as the error.
///
/// # Examples
///
/// ```
/// fn sum_voxels(path: &str) -> neuroimg::Result<f64> {
///     let volume = neuroimg::read(path)?;
///     Ok(volume.values()?.iter().sum())
/// }
///
/// assert!(sum_voxels("missing.nii").is_err());
/// ```
pub type Result<T> = std::result::Result<T, Error>;

/// Builds an [`Error::Failed`] from a message.
pub(crate) fn failed(message: impl std::fmt::Display) -> Error {
    Error::Failed(message.to_string())
}
