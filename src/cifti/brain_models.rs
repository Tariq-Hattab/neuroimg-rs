// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::Serialize;

/// A brain model read from a file: a run of matrix rows from one brain structure.
///
/// [`BrainModelSpecification`] defines a brain model of a new file.
///
/// # Examples
///
/// ```
/// use neuroimg::cifti::{BrainModelKind, DenseCifti};
///
/// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
/// let model = &image.brain_models()[1];
/// assert_eq!(model.structure, "CIFTI_STRUCTURE_CORTEX_RIGHT");
/// // Zero-based rows 3 and 4 hold two of the six vertices.
/// assert_eq!((model.offset, model.count), (3, 2));
/// assert_eq!(model.kind, BrainModelKind::Surface { vertex_count: 6 });
/// # Ok::<(), neuroimg::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct BrainModel {
    /// Structure name with its prefix, such as `CIFTI_STRUCTURE_CORTEX_LEFT`.
    pub structure: String,
    /// Zero-based row of the first grayordinate.
    pub offset: usize,
    /// Number of grayordinates.
    pub count: usize,
    /// Whether the grayordinates are vertices or voxels.
    ///
    /// One structure can have a surface model and a voxel model.
    #[serde(flatten)]
    pub kind: BrainModelKind,
}

/// The kind of locations in a [`BrainModel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BrainModelKind {
    /// Vertices of one surface.
    Surface {
        /// Number of vertices in the whole surface, including the vertices without a row.
        vertex_count: usize,
    },
    /// Voxels of the volume that [`Geometry::volume_shape`](super::Geometry::volume_shape) describes.
    Voxels,
}

/// The surface vertex or voxel of one grayordinate.
///
/// # Examples
///
/// ```
/// use neuroimg::cifti::{DenseCifti, Grayordinate};
///
/// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
/// let expected = Grayordinate::Vertex {
///     structure: "CIFTI_STRUCTURE_CORTEX_LEFT".into(),
///     vertex: 2,
/// };
/// assert_eq!(image.grayordinates()[1], expected);
/// # Ok::<(), neuroimg::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Grayordinate {
    /// A surface vertex.
    Vertex {
        /// Structure name with its prefix, such as `CIFTI_STRUCTURE_CORTEX_LEFT`.
        structure: String,
        /// Zero-based surface vertex index.
        vertex: usize,
    },
    /// Zero-based voxel indices along the axes of [`Geometry::volume_shape`](super::Geometry::volume_shape).
    Voxel([usize; 3]),
}

/// A brain model of a new file.
///
/// [`BrainModel`] is the form that [`DenseCifti::brain_models`](super::DenseCifti::brain_models) returns.
///
/// # Examples
///
/// ```
/// use neuroimg::cifti::{BrainModelSpecification, DenseCifti, Maps, Specification};
///
/// // Vertices 0 and 2 of a surface with 3 vertices.
/// let model = BrainModelSpecification::Surface {
///     structure: "CIFTI_STRUCTURE_CORTEX_LEFT".into(),
///     vertices: vec![0, 2],
///     vertex_count: 3,
/// };
/// let spec = Specification {
///     brain_models: vec![model],
///     maps: Maps::Scalars {
///         names: vec!["thickness".into()],
///     },
///     volume_affine: None,
///     volume_shape: None,
/// };
/// # let folder = tempfile::tempdir()?.keep();
/// // `folder` is the path of an existing folder.
/// let path = folder.join("thickness.dscalar.nii");
/// let image = DenseCifti::create(&path, &spec, &[2.5, 3.0])?;
/// assert_eq!(image.brain_models()[0].count, 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BrainModelSpecification {
    /// Vertices of one surface.
    Surface {
        /// Structure name, such as `CIFTI_STRUCTURE_CORTEX_LEFT`. The prefix
        /// `CIFTI_STRUCTURE_` is optional. CiftiLib lists the names in `StructureEnum.cxx`.
        structure: String,
        /// Zero-based vertex index of each row, in row order.
        vertices: Vec<usize>,
        /// Number of vertices in the whole surface, including the vertices without a row.
        vertex_count: usize,
    },
    /// Voxels of the volume that [`Specification::volume_shape`](super::Specification::volume_shape) describes.
    Voxels {
        /// Structure name, such as `CIFTI_STRUCTURE_CORTEX_LEFT`. The prefix
        /// `CIFTI_STRUCTURE_` is optional. CiftiLib lists the names in `StructureEnum.cxx`.
        structure: String,
        /// Zero-based voxel indices of each row, in row order.
        voxels: Vec<[usize; 3]>,
    },
}
