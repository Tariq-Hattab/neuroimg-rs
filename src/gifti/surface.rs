// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Defines meshes for the Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI).

use crate::Result;
use std::collections::BTreeMap;

/// A transform from the stored vertices to another coordinate space.
///
/// # Examples
///
/// ```
/// use neuroimg::gifti;
///
/// let surface = gifti::read("test_data/reference/mesh.surf.gii")?;
/// let system = &surface.coordinate_systems[0];
/// assert_eq!(system.data_space, "NIFTI_XFORM_SCANNER_ANAT");
/// assert_eq!(system.transformed_space, "NIFTI_XFORM_TALAIRACH");
/// # Ok::<(), neuroimg::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinateSystem {
    /// Coordinate space of the stored vertices, as a transform name of the
    /// Neuroimaging Informatics Technology Initiative (NIfTI), such as
    /// `NIFTI_XFORM_SCANNER_ANAT`. Empty when the file states none.
    pub data_space: String,
    /// Coordinate space after the transform, as a NIfTI transform name such as
    /// `NIFTI_XFORM_MNI_152`. Empty when the file states none.
    pub transformed_space: String,
    /// Homogeneous matrix, row by row, that maps `data_space` to `transformed_space`.
    pub transform: [[f64; 4]; 4],
}

/// A triangle mesh with the coordinate systems and metadata of its GIFTI file.
///
/// The vertices stay in the stored coordinate space. This crate never applies the transforms in
/// [`coordinate_systems`](Self::coordinate_systems).
///
/// # Examples
///
/// ```
/// use neuroimg::gifti;
///
/// let surface = gifti::read("test_data/reference/mesh.surf.gii")?;
/// assert_eq!(surface.vertices.len(), 4);
/// assert_eq!(surface.pointset_metadata["AnatomicalStructurePrimary"], "CortexLeft");
/// # Ok::<(), neuroimg::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Surface {
    /// The x, y and z coordinates of each vertex, as stored. This crate does not check or convert
    /// their unit.
    pub vertices: Vec<[f32; 3]>,
    /// Three zero-based vertex indices per triangle.
    pub triangles: Vec<[usize; 3]>,
    /// Coordinate systems of the pointset array.
    pub coordinate_systems: Vec<CoordinateSystem>,
    /// Metadata of the whole file, by name.
    pub metadata: BTreeMap<String, String>,
    /// Metadata of the pointset array, by name.
    pub pointset_metadata: BTreeMap<String, String>,
    /// Metadata of the triangle array, by name.
    pub triangle_metadata: BTreeMap<String, String>,
}

impl Surface {
    /// Creates a surface without coordinate systems or metadata.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed) when:
    ///
    /// - `vertices` or `triangles` is empty or has more than 2,147,483,647 entries, the largest
    ///   count that `gifti_clib` stores
    /// - a coordinate is not finite
    /// - a triangle index is not below the number of vertices
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::gifti::Surface;
    ///
    /// let vertices = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    /// let surface = Surface::new(vertices.clone(), vec![[0, 1, 2]])?;
    /// assert_eq!(surface.triangles.len(), 1);
    ///
    /// // Vertex 3 does not exist.
    /// assert!(Surface::new(vertices, vec![[0, 1, 3]]).is_err());
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    pub fn new(vertices: Vec<[f32; 3]>, triangles: Vec<[usize; 3]>) -> Result<Self> {
        let surface = Self {
            vertices,
            triangles,
            coordinate_systems: Vec::new(),
            metadata: BTreeMap::new(),
            pointset_metadata: BTreeMap::new(),
            triangle_metadata: BTreeMap::new(),
        };
        surface.validate()?;
        Ok(surface)
    }
}
