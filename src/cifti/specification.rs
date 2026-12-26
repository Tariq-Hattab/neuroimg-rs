// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BrainModelSpecification, Maps};
use serde::Serialize;

/// The brain models, columns and volume geometry of a new file.
///
/// # Examples
///
/// ```
/// use neuroimg::cifti::{BrainModelSpecification, DenseCifti, Maps, Specification};
///
/// // One voxel of a volume with 2 x 2 x 2 voxels of 3 mm.
/// let spec = Specification {
///     brain_models: vec![BrainModelSpecification::Voxels {
///         structure: "CIFTI_STRUCTURE_THALAMUS_LEFT".into(),
///         voxels: vec![[1, 0, 0]],
///     }],
///     maps: Maps::Scalars {
///         names: vec!["volume".into()],
///     },
///     volume_affine: Some([
///         [3.0, 0.0, 0.0, 0.0],
///         [0.0, 3.0, 0.0, 0.0],
///         [0.0, 0.0, 3.0, 0.0],
///         [0.0, 0.0, 0.0, 1.0],
///     ]),
///     volume_shape: Some([2, 2, 2]),
/// };
/// # let folder = tempfile::tempdir()?.keep();
/// // `folder` is the path of an existing folder.
/// let path = folder.join("volume.dscalar.nii");
/// let image = DenseCifti::create(&path, &spec, &[27.0])?;
/// assert_eq!(image.geometry().volume_shape, Some([2, 2, 2]));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Specification {
    /// Brain models in row order.
    pub brain_models: Vec<BrainModelSpecification>,
    /// Matrix columns.
    pub maps: Maps,
    /// Voxel-to-world matrix in millimeters, row by row. Voxel models require it. A file without
    /// voxel models does not store it.
    ///
    /// # Coordinates
    ///
    /// The matrix gives right, anterior, superior (RAS) coordinates. [`DenseCifti::create`](super::DenseCifti::create) does
    /// not convert a matrix from another [space](crate::volume#coordinate-spaces).
    ///
    /// # Rounding
    ///
    /// CiftiLib rounds each value to a 32-bit float and writes it as text with seven decimals. The
    /// text is in millimeters when the smallest voxel spacing is at least 0.05 and below 50
    /// millimeters. For any other spacing, CiftiLib scales the matrix by the power of 1,000 that
    /// brings the spacing into that range.
    pub volume_affine: Option<[[f64; 4]; 4]>,
    /// Number of voxels along each volume axis. Voxel models require it. A file without voxel
    /// models does not store it.
    pub volume_shape: Option<[usize; 3]>,
}

/// The volume geometry and surface vertex counts read from a file.
///
/// # Examples
///
/// ```
/// use neuroimg::cifti::DenseCifti;
///
/// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
/// let geometry = image.geometry();
/// assert_eq!(geometry.volume_shape, Some([5, 6, 3]));
/// assert_eq!(geometry.vertex_counts["CIFTI_STRUCTURE_CORTEX_RIGHT"], 6);
/// # Ok::<(), neuroimg::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Geometry {
    /// Voxel-to-world matrix in millimeters, row by row, when the file has voxel models. It gives
    /// right, anterior, superior (RAS) coordinates.
    pub volume_affine: Option<[[f64; 4]; 4]>,
    /// Number of voxels along each volume axis, when the file has voxel models.
    pub volume_shape: Option<[usize; 3]>,
    /// Number of vertices in each whole surface, by structure name with its prefix.
    pub vertex_counts: std::collections::BTreeMap<String, usize>,
}
