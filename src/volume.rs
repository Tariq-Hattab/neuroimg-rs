// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Voxel data, geometry and header metadata shared by the four volume readers.
//!
//! [`read`] returns a [`Volume`] with its voxels, its [`Geometry`] and a [`HeaderReport`].
//!
//! # Formats
//!
//! - [Neuroimaging Informatics Technology Initiative (NIfTI)](https://nifti.nimh.nih.gov/),
//!   versions 1 and 2
//! - [Massachusetts General Hospital (MGH)](https://surfer.nmr.mgh.harvard.edu/fswiki/FsTutorial/MghFormat),
//!   the FreeSurfer volume format
//! - [Nearly Raw Raster Data (NRRD)](https://teem.sourceforge.net/nrrd/format.html)
//! - [MetaImage](https://insightsoftwareconsortium.github.io/ITKWikiArchive/Wiki/ITK/MetaIO/Documentation/),
//!   the image format of the MetaIO library
//!
//! # Coordinate spaces
//!
//! Right, anterior, superior (RAS) coordinates increase toward the right, anterior and superior
//! sides of the body.
//!
//! Left, posterior, superior (LPS) coordinates increase toward the left, posterior and superior
//! sides.

mod affine;
mod error;
mod types;

pub use crate::io::{header_text::FoundString, read};
pub(crate) use affine::validate_affine;
pub(crate) use error::malformed;
pub use error::{VolumeError, VolumeResult};
pub use types::{
    Extension, Format, Geometry, HeaderReport, ReferenceSpace, ScalarVoxel, Scale, TextField,
    Volume, VoxelType,
};
