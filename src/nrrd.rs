// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads Nearly Raw Raster Data (NRRD) files, as the
//! [Teem format definition](https://teem.sourceforge.net/nrrd/format.html) describes them.
//!
//! The voxels can follow the header (attached data) or be in other files (detached data). The
//! `data file` field gives one name, a `LIST` or a numbered pattern.
//!
//! The reader decodes the encodings `raw`, `ascii`, `hex`, `gzip` and `bzip2`. It applies
//! `line skip` and `byte skip`.

mod read;

pub(crate) use read::decode;
pub use read::read;
