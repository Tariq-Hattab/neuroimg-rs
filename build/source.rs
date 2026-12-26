// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::{fs, path::Path};

pub(crate) fn read_text(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}
pub(crate) fn write_text(path: &Path, text: &str) {
    fs::write(path, text).unwrap_or_else(|error| panic!("Cannot write {}: {error}", path.display()))
}

/// Replaces text that must occur once in an upstream source.
pub(crate) fn replace_once(source: &str, upstream: &str, replacement: &str) -> String {
    assert_eq!(
        source.matches(upstream).count(),
        1,
        "Upstream source changed: {upstream}"
    );
    source.replace(upstream, replacement)
}
