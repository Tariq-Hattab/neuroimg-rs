// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BrainModel, Geometry, Grayordinate, Maps, ffi::CiftiFile};

/// An open dense matrix with one row per grayordinate.
///
/// Opening loads the brain models, the geometry and the [`Maps`] that describe the columns. The
/// matrix values stay on disk, and each read method loads the values that it returns.
///
/// # Examples
///
/// ```
/// use neuroimg::cifti::DenseCifti;
///
/// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
/// assert_eq!(image.read_rows(0, 1)?.len(), image.columns());
/// # Ok::<(), neuroimg::Error>(())
/// ```
///
/// # Clones and threads
///
/// The file stays open until the last clone is dropped. Clones share one file handle. Threads can
/// use the same value or its clones, and their reads run one after another.
#[derive(Debug, Clone)]
pub struct DenseCifti {
    pub(super) source: CiftiFile,
    pub(super) rows: usize,
    pub(super) columns: usize,
    pub(super) brain_models: Vec<BrainModel>,
    pub(super) grayordinates: Vec<Grayordinate>,
    pub(super) geometry: Geometry,
    pub(super) maps: Maps,
}

impl DenseCifti {
    /// Returns the number of matrix rows, one per grayordinate.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// assert_eq!(image.rows(), 7);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Returns the number of matrix columns, one per map or time point.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// assert_eq!(image.columns(), 3);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// Returns the brain models in row order.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// let models = image.brain_models();
    /// assert_eq!(models[1].structure, "CIFTI_STRUCTURE_CORTEX_RIGHT");
    /// assert_eq!((models[1].offset, models[1].count), (3, 2));
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn brain_models(&self) -> &[BrainModel] {
        &self.brain_models
    }

    /// Returns the surface vertex or voxel of each row.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::{DenseCifti, Grayordinate};
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// let grayordinates = image.grayordinates();
    /// assert!(matches!(grayordinates[1], Grayordinate::Vertex { vertex: 2, .. }));
    /// assert_eq!(grayordinates[5], Grayordinate::Voxel([3, 1, 2]));
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn grayordinates(&self) -> &[Grayordinate] {
        &self.grayordinates
    }

    /// Returns the time between consecutive time points of a series, in seconds.
    ///
    /// The result is `None` when the columns are scalar or label maps.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// assert_eq!(image.time_step(), Some(0.72));
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn time_step(&self) -> Option<f64> {
        match &self.maps {
            Maps::Series { step, .. } => Some(*step),
            _ => None,
        }
    }
    /// Returns the map names, the label tables or the times of the columns.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::{DenseCifti, Maps};
    ///
    /// let image = DenseCifti::open("test_data/reference/scalars.dscalar.nii")?;
    /// let expected = Maps::Scalars {
    ///     names: vec!["thickness".into(), "curvature".into()],
    /// };
    /// assert_eq!(image.maps(), &expected);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn maps(&self) -> &Maps {
        &self.maps
    }

    /// Returns the volume geometry and the vertex count of each surface.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// let geometry = image.geometry();
    /// assert_eq!(geometry.volume_shape, Some([5, 6, 3]));
    /// assert_eq!(geometry.vertex_counts["CIFTI_STRUCTURE_CORTEX_LEFT"], 7);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn geometry(&self) -> &Geometry {
        &self.geometry
    }
}
