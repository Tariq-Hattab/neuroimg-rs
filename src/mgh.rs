// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the FreeSurfer Massachusetts General Hospital (MGH) format, after gzip decompression.
//!
//! The voxels follow the 284-byte big-endian header. Optional scan parameters and tags follow the
//! voxels. Tags can hold free text, such as the command line that made the file. The reader also
//! looks for strings in the bytes after the voxels.
//!
//! Offsets follow from the field order in the
//! [FreeSurfer description](https://surfer.nmr.mgh.harvard.edu/fswiki/FsTutorial/MghFormat).

mod read;

pub(crate) use read::decode;
pub use read::read;
