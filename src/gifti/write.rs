// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes the Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI).

use super::{Surface, ffi};
use crate::Result;
use crate::error::failed;
use std::path::Path;

/// Writes a surface with its coordinate systems and metadata to a new GIFTI file.
///
/// The file uses Extensible Markup Language (XML). Both arrays use `GZipBase64Binary`.
/// An existing file stays unchanged. A failed write can leave a partial file.
///
/// # Errors
///
/// Returns [`Error::Failed`](crate::Error::Failed) when:
///
/// - the geometry fails a check of [`Surface::new`]
/// - a transform value is not finite
/// - a metadata entry or a coordinate-space name contains a character that
///   [XML 1.0, section 2.2](https://www.w3.org/TR/xml/#charsets) does not allow
/// - [`Surface::vertices`] or [`Surface::triangles`] has more than 177,185,118 entries, the limit
///   of the `gifti_clib` compression buffer
/// - the path ends in `.gz`, is not valid UTF-8 or already exists, or the file cannot be written
///
/// # Examples
///
/// ```
/// use neuroimg::gifti::{self, Surface};
///
/// # let folder = tempfile::tempdir()?.keep();
/// // `folder` is the path of an existing folder.
/// let path = folder.join("triangle.surf.gii");
/// let surface = Surface::new(
///     vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
///     vec![[0, 1, 2]],
/// )?;
/// gifti::write(&path, &surface)?;
///
/// assert_eq!(gifti::read(&path)?, surface);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Text
///
/// A carriage return, or a carriage return and a line feed, reads back as one line feed, as
/// [XML 1.0, section 2.11](https://www.w3.org/TR/xml/#sec-line-ends) requires.
pub fn write(path: impl AsRef<Path>, surface: &Surface) -> Result<()> {
    let path = path.as_ref();
    surface.validate()?;
    // gifti_clib writes plain text for every file name, also for one that ends in `.gz`.
    if path.to_string_lossy().to_lowercase().ends_with(".gz") {
        return Err(failed("GIFTI output cannot end in .gz"));
    }
    ffi::write_surface(path, surface)
}
