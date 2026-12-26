// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Defines the error of reading, creating and decoding a volume.

use std::path::PathBuf;

/// A failure to read or create a volume, or to decode its voxels.
///
/// # Examples
///
/// ```
/// use neuroimg::VolumeError;
///
/// let result = neuroimg::read("missing.nii");
/// assert!(matches!(result, Err(VolumeError::Io { .. })));
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VolumeError {
    /// A file, or the folder of a header, could not be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// The stored voxels have a different type from the one the caller specified.
    #[error("requested {requested:?} voxels but the volume holds {stored:?}")]
    TypeMismatch {
        /// The type of the voxels in the volume.
        stored: super::VoxelType,
        /// The type that the caller requested.
        requested: super::VoxelType,
    },
    /// The contents of the file or of the [`Volume`](super::Volume) are malformed.
    #[error("{0}")]
    Malformed(String),
    /// The file format, voxel type or encoding is not one that this crate decodes.
    #[error("{0}")]
    Unsupported(String),
}

/// The result of a volume operation, with [`VolumeError`] as the error.
pub type VolumeResult<T> = Result<T, VolumeError>;

pub(crate) fn malformed(message: impl Into<String>) -> VolumeError {
    VolumeError::Malformed(message.into())
}
