// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Version, ffi};
use crate::error::failed;
use crate::volume::{Scale, validate_affine};
use crate::{Result, Volume};
use std::path::Path;

/// Returns the voxel-to-world matrix of the volume, or `None` when it has no orientation.
///
/// The matrix gives right, anterior, superior (RAS) coordinates.
fn affine(volume: &Volume) -> Result<Option<[[f64; 4]; 4]>> {
    let geometry = &volume.geometry;
    let mut matrix = geometry.affine.unwrap_or_else(|| {
        std::array::from_fn(|r| std::array::from_fn(|c| if r == c { 1. } else { 0. }))
    });
    // Build a missing matrix from the direction, spacing and origin.
    if geometry.affine.is_none() {
        let mut unoriented = matrix;
        for (axis, spacing) in volume.spacing.iter().take(3).enumerate() {
            unoriented[axis][axis] = *spacing;
        }
        for axis in 0..volume.dims.len().min(3) {
            if let Some(direction) = geometry.direction.get(axis) {
                if direction.iter().skip(3).any(|value| *value != 0.) {
                    return Err(failed(
                        "The directions of the first three axes must be spatial",
                    ));
                }
                for (row, values) in matrix.iter_mut().take(3).enumerate() {
                    values[axis] = direction.get(row).copied().unwrap_or(0.) * volume.spacing[axis];
                }
            } else {
                matrix[axis][axis] = volume.spacing[axis];
            }
        }
        if geometry
            .direction
            .iter()
            .skip(3)
            .flat_map(|direction| direction.iter().take(3))
            .any(|value| *value != 0.)
        {
            return Err(failed(
                "Only the first three axes can have a direction in space",
            ));
        }
        // A volume with two axes states no direction for the third axis. The matrix then gets a
        // third axis of length 1 that is perpendicular to the other two.
        if volume.dims.len() == 2 && geometry.direction.iter().all(|axis| axis.len() >= 3) {
            let column = |axis: usize| [matrix[0][axis], matrix[1][axis], matrix[2][axis]];
            let (a, b) = (column(0), column(1));
            let normal = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            let length = normal.iter().map(|value| value * value).sum::<f64>().sqrt();
            if length > 0. {
                for (row, value) in normal.into_iter().enumerate() {
                    matrix[row][2] = value / length;
                }
            }
        }
        let origin = || geometry.origin.iter().copied().take(3);
        if origin().any(f64::is_nan) && origin().any(|value| !value.is_nan() && value != 0.) {
            return Err(failed(
                "The position lacks a value for some axes. Complete or clear Geometry::origin",
            ));
        }
        for (row, value) in origin().enumerate() {
            matrix[row][3] = if value.is_nan() { 0. } else { value };
        }
        if geometry.space.is_empty() {
            if matrix == unoriented {
                return Ok(None);
            }
            return Err(failed(
                "The volume has a position but no coordinate space. Set Geometry::space, for \
                 example to RAS or LPS",
            ));
        }
    }
    // Reduce a spelled-out space such as `left-posterior-superior` to its initials.
    let mut space = geometry.space.to_ascii_uppercase();
    if space.contains('-') {
        space = space
            .split('-')
            .map(|word| match word {
                "RIGHT" => 'R',
                "LEFT" => 'L',
                "ANTERIOR" => 'A',
                "POSTERIOR" => 'P',
                "SUPERIOR" => 'S',
                "INFERIOR" => 'I',
                _ => '?',
            })
            .collect();
    }
    // Negate the rows that point left, posterior or inferior.
    if !space.is_empty() {
        let s = space.as_bytes();
        if s.len() != 3
            || !b"RL".contains(&s[0])
            || !b"AP".contains(&s[1])
            || !b"SI".contains(&s[2])
        {
            return Err(failed(format!(
                "Geometry::space is {:?}. Use three directions such as RAS or \
                 left-posterior-superior",
                volume.geometry.space
            )));
        }
        for row in 0..3 {
            if !b"RAS".contains(&s[row]) {
                for value in &mut matrix[row] {
                    *value = -*value;
                }
            }
        }
    }
    validate_affine(&matrix)?;
    Ok(Some(matrix))
}

/// Writes a volume to a new NIfTI file.
///
/// The function keeps the stored type and scaling of the voxels and does not write
/// [`Volume::header`].
///
/// # Errors
///
/// Returns [`Error::Failed`](crate::Error::Failed) when:
///
/// - the file name does not end in `.nii` or `.nii.gz`, ignoring case
/// - the path is not valid UTF-8 or already exists, or the file cannot be written
/// - [`VoxelType::is_decodable`] is false for the voxel type
/// - the volume has no axes, more than seven axes or an axis of length 0
/// - an axis is longer than 32,767 voxels and `version` is [`Version::One`]
/// - the length of [`Volume::data`] does not match the axis lengths and the voxel type
/// - the spacing does not hold one finite value per axis
/// - the spacing of one of the first three axes is not positive, or another spacing is negative
/// - the scaling has a slope of zero or a value that is not finite
/// - the voxel-to-world matrix is not finite or not invertible, or its last row is not `0 0 0 1`
/// - the spacing, scaling or matrix breaks one of these rules after [`Version::One`] rounds it
/// - [`Geometry::affine`] is `None`, and a nonempty [`Geometry::direction`] lacks a vector for one
///   of the first three axes
/// - [`Geometry::affine`] is `None`, and a direction mixes the three spatial coordinates with
///   others
/// - the space is not three axes in the order right or left, anterior or posterior, superior or
///   inferior
/// - [`Geometry::affine`] is `None`, and the first three values of the origin hold both a NaN and a
///   nonzero number
/// - [`Geometry::affine`] is `None` and the space is empty, although the volume has a nonzero
///   origin or directions other than x, y and z
///
/// # Examples
///
/// ```
/// use neuroimg::nifti::{self, Version};
/// use neuroimg::volume::{Volume, VoxelType};
///
/// let dims = vec![2, 2, 1];
/// let spacing = vec![2.0, 2.0, 3.0];
/// let volume = Volume::new(dims, spacing, VoxelType::U8, vec![10, 20, 30, 40])?;
/// # let folder = tempfile::tempdir()?.keep();
/// // `folder` is the path of an existing folder.
/// let path = folder.join("small.nii.gz");
/// nifti::write(&path, &volume, Version::Two)?;
///
/// let copy = neuroimg::read(&path)?;
/// assert_eq!(copy.spacing, volume.spacing);
/// assert_eq!(copy.values()?, [10.0, 20.0, 30.0, 40.0]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Output file
///
/// If the file name ends in `.gz`, ignoring case, the function compresses the file with gzip. An
/// existing file stays unchanged. A failed write can leave a partial file.
///
/// # Geometry
///
/// The header's `sform` stores the voxel-to-world matrix with x toward the right, y toward anterior
/// and z toward superior (RAS). If [`Geometry::space`] states other directions for these axes, the
/// function converts the matrix.
///
/// The function accepts a space as three initials or as three words joined by hyphens, ignoring
/// case. For example, `LPS` and `left-posterior-superior` mean the same space.
///
/// If [`Geometry::affine`] is `None`, the matrix comes from the directions, spacing and origin.
/// Without directions, the voxel axes follow x, y and z. A NaN in the origin counts as 0. The
/// header keeps only the first three values of the origin, so the start time of a series is lost.
///
/// If [`Geometry::affine`] is set, the function ignores the directions and the origin.
///
/// The `sform_code` states [`Geometry::reference`], or a scanner space when it is `None`.
///
/// With an empty [`Geometry::space`], a [`Geometry::affine`] counts as RAS. A volume with neither
/// of them has no orientation. The header then states only the spacing, without a
/// [`Geometry::reference`].
///
/// # Units
///
/// The header states millimeters and seconds, so the geometry and spacing must use these units. The
/// function does not check them. If they differ, it writes the numbers unchanged and the file
/// states wrong sizes. A volume from a file in other units has a note about them in
/// [`HeaderReport::notes`](crate::volume::HeaderReport::notes).
///
/// # Messages on standard error
///
/// If a floating-point volume has a scaling other than slope 1 and intercept 0, CiftiLib prints a
/// warning to standard error.
///
/// [`VoxelType::is_decodable`]: crate::volume::VoxelType::is_decodable
/// [`Geometry::affine`]: crate::volume::Geometry::affine
/// [`Geometry::direction`]: crate::volume::Geometry::direction
/// [`Geometry::reference`]: crate::volume::Geometry::reference
/// [`Geometry::space`]: crate::volume::Geometry::space
pub fn write(path: impl AsRef<Path>, volume: &Volume, version: Version) -> Result<()> {
    let path = path.as_ref();
    let name = path.to_string_lossy().to_lowercase();
    if !name.ends_with(".nii") && !name.ends_with(".nii.gz") {
        return Err(failed("NIfTI output must end in .nii or .nii.gz"));
    }
    if !volume.voxel_type.is_decodable() {
        return Err(failed("NIfTI writing does not support this voxel type"));
    }
    if volume.dims.is_empty() || volume.dims.len() > 7 || volume.dims.contains(&0) {
        return Err(failed("NIfTI requires one to seven nonempty dimensions"));
    }
    if version == Version::One && volume.dims.iter().any(|&size| size > i16::MAX as usize) {
        return Err(failed("A NIfTI-1 axis cannot exceed 32767 voxels"));
    }
    let count = volume
        .dims
        .iter()
        .try_fold(1usize, |total, &size| total.checked_mul(size))
        .ok_or_else(|| failed("Voxel count overflow"))?;
    if count.checked_mul(volume.voxel_type.size()) != Some(volume.data.len()) {
        return Err(failed("Voxel byte count does not match image dimensions"));
    }
    // NIfTI-1 stores 32-bit floats, so the checks use the rounded numbers.
    let stored = |value: f64| match version {
        Version::One => f64::from(value as f32),
        Version::Two => value,
    };
    if volume.spacing.len() != volume.dims.len()
        || volume.spacing.iter().enumerate().any(|(axis, &value)| {
            let value = stored(value);
            !value.is_finite() || value < 0. || (axis < 3 && value == 0.)
        })
    {
        return Err(failed(
            "Each spatial axis requires a finite positive spacing, and other axes cannot have a \
             negative one",
        ));
    }
    let spatial_axes = volume.dims.len().min(3);
    if volume.geometry.affine.is_none()
        && !volume.geometry.direction.is_empty()
        && (volume.geometry.direction.len() < spatial_axes
            || volume
                .geometry
                .direction
                .iter()
                .take(spatial_axes)
                .any(Vec::is_empty))
    {
        return Err(failed(
            "Each of the first three axes must be spatial and have a vector in Geometry::direction",
        ));
    }
    let scale = volume.scale.unwrap_or(Scale {
        slope: 1.,
        intercept: 0.,
    });
    if !stored(scale.slope).is_finite()
        || stored(scale.slope) == 0.
        || !stored(scale.intercept).is_finite()
    {
        return Err(failed(
            "Scaling requires a finite nonzero slope and finite intercept",
        ));
    }
    let matrix = affine(volume)?;
    if let Some(matrix) = matrix {
        validate_affine(&matrix.map(|row| row.map(stored)))?;
    }
    ffi::write_volume(path, volume, version, matrix.as_ref())
}
