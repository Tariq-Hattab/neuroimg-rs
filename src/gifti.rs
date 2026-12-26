// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads and writes triangle meshes in the Geometry Format under the Neuroimaging Informatics
//! Technology Initiative (GIFTI).
//!
//! A GIFTI file is an Extensible Markup Language (XML) document that holds data arrays. The
//! pointset array holds the vertex coordinates. The triangle array holds three vertex indices per
//! triangle. See the [GIFTI project page](https://www.nitrc.org/projects/gifti/).
//!
//! [`gifti_clib`](https://github.com/NIFTI-Imaging/gifti_clib) prints file and parsing errors
//! to standard error. The returned error omits that message.

mod ffi;
mod read;
mod surface;
mod validation;
mod write;

pub use read::{read, read_triangles};
pub use surface::{CoordinateSystem, Surface};
pub use write::write;
