// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads and writes dense Connectivity Informatics Technology Initiative (CIFTI) matrices.
//!
//! The [CIFTI format][format] stores a matrix of brain data inside a
//! Neuroimaging Informatics Technology Initiative (NIfTI) file. An extension of the file header
//! describes the rows and columns in Extensible Markup Language (XML).
//!
//! A *grayordinate* is one brain location: a surface vertex or a voxel. A *brain model* is a run of
//! consecutive grayordinates from one brain structure.
//!
//! In a *dense* CIFTI file, each matrix row holds one grayordinate. The brain models list the
//! grayordinates in row order.
//!
//! Each column holds one time point of a *series*, one *scalar map* or one *label map*. A scalar
//! map holds measurements, such as cortical thickness. A label map holds integer keys, and its
//! *label table* gives each key a name and a color.
//!
//! [`DenseCifti::open`] reads a file. [`DenseCifti::create`] writes one.
//! When you write a single map from an open file, the writer keeps the brain models and volume
//! geometry. It omits the other header fields and file metadata.
//!
//! [format]: https://www.nitrc.org/projects/cifti/

mod brain_models;
mod ffi;
mod file;
mod maps;
mod read;
mod specification;
mod write;

pub use brain_models::{BrainModel, BrainModelKind, BrainModelSpecification, Grayordinate};
pub use file::DenseCifti;
pub use maps::{Label, Maps};
pub use specification::{Geometry, Specification};
