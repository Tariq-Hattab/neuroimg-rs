// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI).

use super::{Surface, ffi};
use crate::Result;
use std::path::Path;

/// Reads the triangle mesh of a GIFTI file.
///
/// The file must hold one float32 pointset array and one int32 triangle array. The function ignores
/// other arrays, such as per-vertex data.
///
/// # Encodings
///
/// The two arrays can have the encoding `ASCII`, `Base64Binary` or `GZipBase64Binary`. The whole
/// file can also be gzip-compressed.
///
/// # Errors
///
/// Returns [`Error::Failed`](crate::Error::Failed) when:
///
/// - the path is not valid UTF-8, or the file cannot be read as GIFTI
/// - an array is stored in an external binary file
/// - an array states an invalid `Dimensionality` or size
/// - a pointset or triangle array states no valid `ArrayIndexingOrder`, or is not ASCII and states
///   no valid `Endian`
/// - the file does not hold exactly one pointset array and one triangle array of these types, with
///   three values per row
/// - a triangle index is negative, or the geometry fails a check of [`Surface::new`]
/// - a transform value is not finite
/// - the vertex, triangle or transform data is damaged or does not match the declared size
/// - the text of the pointset or triangle array is longer than 2,147,483,645 characters, the limit
///   of the `gifti_clib` text buffer
/// - a compressed pointset or triangle array has more than 177,185,118 rows, the limit of the
///   `gifti_clib` compression buffer
/// - a metadata name repeats
///
/// # Examples
///
/// ```
/// use neuroimg::gifti;
///
/// let surface = gifti::read("test_data/reference/mesh.surf.gii")?;
/// assert_eq!(surface.vertices[1], [10.5, 0.0, -1.0]);
/// assert_eq!(surface.triangles, [[0, 1, 2], [1, 3, 2]]);
/// # Ok::<(), neuroimg::Error>(())
/// ```
pub fn read(path: impl AsRef<Path>) -> Result<Surface> {
    let surface = ffi::read_surface(path.as_ref())?;
    surface.validate()?;
    Ok(surface)
}

/// Reads only the triangles of a GIFTI file.
///
/// Use this function for a file without vertices, which [`fn@read`] rejects. It loads the whole file,
/// as [`fn@read`] does.
///
/// # Errors
///
/// Returns [`Error::Failed`](crate::Error::Failed) when:
///
/// - the path is not valid UTF-8, or the file cannot be read as GIFTI
/// - an array is stored in an external binary file
/// - an array states an invalid `Dimensionality` or size
/// - a pointset or triangle array states no valid `ArrayIndexingOrder`, or is not ASCII and states
///   no valid `Endian`
/// - the file does not hold exactly one int32 triangle array with three indices per row
/// - the triangle data is damaged or does not match the declared size
/// - the text of the triangle array is longer than 2,147,483,645 characters, the limit of the
///   `gifti_clib` text buffer
/// - the triangle array is compressed and has more than 177,185,118 rows, the limit of the
///   `gifti_clib` compression buffer
/// - an index is negative
/// - the file has exactly one pointset array, and an index is not below its vertex count
///
/// # Examples
///
/// ```
/// use neuroimg::gifti;
///
/// // This function also reads a file without vertices.
/// let triangles = gifti::read_triangles("test_data/reference/mesh.surf.gii")?;
/// assert_eq!(triangles, [[0, 1, 2], [1, 3, 2]]);
/// # Ok::<(), neuroimg::Error>(())
/// ```
pub fn read_triangles(path: impl AsRef<Path>) -> Result<Vec<[usize; 3]>> {
    ffi::read_triangles(path.as_ref())
}
