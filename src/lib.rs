// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads and writes brain image volumes, surfaces and matrices with one row per brain location.
//!
//! # File formats
//!
//! | Format | Read | Write |
//! | --- | --- | --- |
//! | Neuroimaging Informatics Technology Initiative (NIfTI) | [`nifti::read`] | [`nifti::write`] |
//! | Massachusetts General Hospital (MGH) | [`mgh::read`] | No |
//! | Nearly Raw Raster Data (NRRD) | [`nrrd::read`] | No |
//! | MetaImage | [`metaimage::read`] | No |
//! | Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI) | [`gifti::read`] | [`gifti::write`] |
//! | Connectivity Informatics Technology Initiative (CIFTI) | [`cifti::DenseCifti::open`] | [`cifti::DenseCifti::create`] |
//!
//! If the volume format is unknown, [`read`] detects it and returns a [`Volume`].
//! Writers keep existing files unchanged. A failed write can leave a partial file.
//!
//! # Examples
//!
//! ```
//! let volume = neuroimg::read("test_data/vendor/volume/nibabel/test.mgz")?;
//! assert_eq!(volume.dims, [3, 4, 5, 2]);
//! assert_eq!(volume.values()?.len(), 3 * 4 * 5 * 2);
//! # Ok::<(), neuroimg::VolumeError>(())
//! ```
//!
//! # Serialization
//!
//! The data types implement [`serde::Serialize`], with camelCase keys. A volume is serialized
//! without [`Volume::data`] and [`TextField::raw`](volume::TextField::raw). The field
//! [`Extension::total_strings`](volume::Extension::total_strings) is left out when it is `None`.
//!
//! The key `kind` states the variant of [`cifti::Maps`], [`cifti::BrainModel`] and
//! [`cifti::BrainModelSpecification`]. The other keys are the fields, as in
//! `{"kind": "scalars", "names": ["thickness"]}`. A [`cifti::Grayordinate`] has the keys `kind` and
//! `value`.
//!
//! In JavaScript Object Notation (JSON), `serde_json` writes a NaN or an infinite number as `null`.

pub mod cifti;
mod error;
pub mod gifti;
mod io;
pub mod metaimage;
pub mod mgh;
pub mod nifti;
pub mod nrrd;
pub mod volume;

pub use error::{Error, Result};
pub use volume::{Volume, VolumeError, VolumeResult, read};

/// Compiles and runs the examples in `README.md`.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
