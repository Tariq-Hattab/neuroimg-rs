// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::compression::decompress_gzip;
use crate::{VolumeError, VolumeResult};
use std::path::Path;
pub(crate) fn read_file(path: &Path) -> VolumeResult<Vec<u8>> {
    std::fs::read(path).map_err(|source| VolumeError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Reads the whole file and expands gzip data before a format reader checks the header.
pub(crate) fn read_bytes(path: &Path) -> VolumeResult<Vec<u8>> {
    let raw = read_file(path)?;
    if raw.starts_with(&[0x1f, 0x8b]) {
        decompress_gzip(&raw)
    } else {
        Ok(raw)
    }
}
