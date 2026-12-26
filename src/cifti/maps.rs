// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::Result;
use crate::error::failed;
use serde::{Deserialize, Serialize};

/// The matrix columns: time points, scalar maps or label maps.
///
/// # Examples
///
/// ```
/// use neuroimg::cifti::{DenseCifti, Maps};
///
/// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
/// let expected = Maps::Series {
///     start: 1.5,
///     step: 0.72,
///     count: 3,
/// };
/// assert_eq!(image.maps(), &expected);
/// # Ok::<(), neuroimg::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[non_exhaustive]
pub enum Maps {
    /// Time points at a fixed interval.
    ///
    /// # Rounding
    ///
    /// CiftiLib writes both times as text with seven decimals. The text is in seconds when the step
    /// is at least 0.05 and below 50 seconds. For any other step, CiftiLib scales both times by the
    /// power of 1,000 that brings the step into that range.
    Series {
        /// Time of the first time point, in seconds.
        start: f64,
        /// Time between consecutive time points, in seconds.
        step: f64,
        /// Number of time points.
        count: usize,
    },
    /// Named scalar maps.
    Scalars {
        /// One name per map.
        names: Vec<String>,
    },
    /// Named label maps.
    Labels {
        /// One name per map.
        names: Vec<String>,
        /// One label table per map.
        tables: Vec<Vec<Label>>,
    },
}

impl Maps {
    /// Returns the name of each scalar or label map.
    ///
    /// The result is empty for a series, whose time points have no names.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/scalars.dscalar.nii")?;
    /// assert_eq!(image.maps().names(), ["thickness", "curvature"]);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    #[must_use]
    pub fn names(&self) -> &[String] {
        match self {
            Self::Series { .. } => &[],
            Self::Scalars { names } | Self::Labels { names, .. } => names,
        }
    }
}

/// One entry of a label table.
///
/// [`DenseCifti::write_label_map`](super::DenseCifti::write_label_map) has an example.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    /// The integer that stands for this label in the matrix.
    pub key: i32,
    /// The name, such as the name of a brain region.
    pub name: String,
    /// The red, green, blue and alpha values.
    ///
    /// Writing requires values from 0 to 1. A table from a file can hold other values.
    pub rgba: [f32; 4],
}

/// Checks that the matrix values, which are read as 32-bit floats, can equal each key.
pub(super) fn validate_label_keys(keys: impl IntoIterator<Item = i32>) -> Result<()> {
    match keys
        .into_iter()
        .find(|&key| f64::from(key as f32) != f64::from(key))
    {
        Some(key) => Err(failed(format!(
            "A 32-bit float cannot hold the label key {key}"
        ))),
        None => Ok(()),
    }
}

/// Checks the label table and that each value is one of its keys.
pub(super) fn validate_labels(
    table: &[Label],
    mut values: impl Iterator<Item = f32>,
) -> Result<()> {
    let keys: std::collections::BTreeSet<_> = table.iter().map(|label| label.key).collect();
    validate_label_keys(keys.iter().copied())?;
    if keys.len() != table.len()
        || table.iter().any(|label| {
            label
                .rgba
                .iter()
                .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        })
        || values.any(|v| {
            !v.is_finite()
                || v.fract() != 0.0
                || v as f64 > i32::MAX as f64
                || (v as f64) < i32::MIN as f64
                || !keys.contains(&(v as i32))
        })
    {
        return Err(failed(
            "Labels require unique keys, unit-range colors and values present in the table",
        ));
    }
    Ok(())
}
