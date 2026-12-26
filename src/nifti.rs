// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads and writes Neuroimaging Informatics Technology Initiative (NIfTI) volumes.

mod ffi;
mod read;
mod version;
mod write;

pub use read::read;
pub(crate) use read::try_decode;
pub use version::Version;
pub use write::write;
