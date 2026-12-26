// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Set `NEUROIMG_ARCHIVE_DIR` for offline builds. Cargo's `--offline` flag does not stop CMake downloads though.

#[path = "build/ciftilib.rs"]
mod ciftilib;
#[path = "build/compile.rs"]
mod compile;
#[path = "build/gifti.rs"]
mod gifti;
#[path = "build/source.rs"]
mod source;

fn main() {
    compile::run();
}
