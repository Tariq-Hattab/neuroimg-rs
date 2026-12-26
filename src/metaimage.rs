// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads MetaImage files (`.mha`, `.mhd`), as the
//! [MetaIO format definition](https://insightsoftwareconsortium.github.io/ITKWikiArchive/Wiki/ITK/MetaIO/Documentation/)
//! describes them.
//!
//! The voxels can follow the header (`LOCAL`) or be in data files. `ElementDataFile` gives one file
//! name, a `LIST` or a numbered pattern.
//!
//! The reader decodes binary voxels, plain or with zlib or gzip compression, and ASCII numbers. It
//! applies `HeaderSize`.
//!
//! Coordinates follow the convention of the Insight Toolkit (ITK). They increase toward the left,
//! posterior and superior (LPS) sides of the body.

mod read;

pub(crate) use read::decode;
pub use read::read;
