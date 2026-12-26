// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

pub(crate) mod bridge;
pub(crate) mod compression;
pub(crate) mod data_files;
pub(crate) mod decode;
mod detect;
mod file;
pub(crate) mod header_text;

pub use detect::read;
pub(crate) use file::{read_bytes, read_file};
