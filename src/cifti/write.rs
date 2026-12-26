// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The writer stores map names and label tables in Extensible Markup Language (XML).

use super::{
    BrainModelKind, BrainModelSpecification, DenseCifti, Grayordinate, Label, Maps, Specification,
    ffi::CiftiFile, maps::validate_labels,
};
use crate::{Result, error::failed, volume::validate_affine};
use std::path::Path;

impl DenseCifti {
    /// Writes a new file with one scalar map called `name` on this file's brain models.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed) when:
    ///
    /// - `name` contains a character that
    ///   [XML 1.0, section 2.2](https://www.w3.org/TR/xml/#charsets) does not allow
    /// - the volume matrix loses its inverse or a finite value when written
    /// - `values` does not hold one value per row
    /// - the path `out` ends in `.gz`, is not valid UTF-8 or already exists, or the file cannot be
    ///   written
    ///
    /// # Examples
    ///
    /// Write the mean of a series as a map called `mean`:
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// # let folder = tempfile::tempdir()?.keep();
    /// // `folder` is the path of an existing folder.
    /// let out = folder.join("mean.dscalar.nii");
    /// let means = [4.75, 6.0, 7.25, 8.5, 9.75, 11.0, 12.25];
    /// image.write_scalar_map(&out, "mean", &means)?;
    ///
    /// let written = DenseCifti::open(&out)?;
    /// assert_eq!(written.maps().names(), ["mean"]);
    /// assert_eq!(written.read_column(0)?, means);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Output file
    ///
    /// An existing file stays unchanged. A failed write can leave a partial file. If
    /// `out` does not end in `.dscalar.nii`, `.dfan.nii` or `.fiberTEMP.nii`, CiftiLib prints a
    /// warning to standard error.
    ///
    /// # Text
    ///
    /// In a name, a carriage return reads back as a line feed. A carriage return and a line feed
    /// read back as one line feed.
    /// [XML 1.0, section 2.11](https://www.w3.org/TR/xml/#sec-line-ends) requires this conversion.
    pub fn write_scalar_map(
        &self,
        out: impl AsRef<Path>,
        name: &str,
        values: &[f32],
    ) -> Result<()> {
        let maps = Maps::Scalars {
            names: vec![name.to_owned()],
        };
        self.write_map(out.as_ref(), maps, values)
    }

    /// Writes a new file with one label map called `name` on this file's brain models.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed) when:
    ///
    /// - a key repeats, is -2,147,483,648, which CiftiLib reserves, or does not fit in a 32-bit
    ///   float
    /// - a color value is outside 0 to 1
    /// - `name` or a label name contains a character that
    ///   [XML 1.0, section 2.2](https://www.w3.org/TR/xml/#charsets) does not allow
    /// - a value is not the key of a label
    /// - the volume matrix loses its inverse or a finite value when written
    /// - `values` does not hold one value per row
    /// - the path `out` ends in `.gz`, is not valid UTF-8 or already exists, or the file cannot be
    ///   written
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::{DenseCifti, Label};
    ///
    /// let image = DenseCifti::open("test_data/reference/labels.dlabel.nii")?;
    /// # let folder = tempfile::tempdir()?.keep();
    /// // `folder` is the path of an existing folder.
    /// let out = folder.join("hemispheres.dlabel.nii");
    /// let label = |key, name: &str, rgba| Label {
    ///     key,
    ///     name: name.into(),
    ///     rgba,
    /// };
    /// let table = [
    ///     label(1, "left", [1.0, 0.0, 0.0, 1.0]),
    ///     label(2, "right", [0.0, 0.0, 1.0, 1.0]),
    /// ];
    /// let values = [1.0, 1.0, 1.0, 2.0, 2.0, 1.0, 1.0];
    /// image.write_label_map(&out, "hemispheres", &table, &values)?;
    ///
    /// assert_eq!(DenseCifti::open(&out)?.read_column(0)?, values);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Label table
    ///
    /// Each value in `values` is the key of one label in `table`. Label names can repeat, but other
    /// programs that use CiftiLib keep only one key per name.
    ///
    /// # Output file
    ///
    /// An existing file stays unchanged. A failed write can leave a partial file. If
    /// `out` does not end in `.dlabel.nii`, CiftiLib prints a warning to standard error.
    ///
    /// # Text
    ///
    /// In a name, a carriage return reads back as a line feed. A carriage return and a line feed
    /// read back as one line feed.
    /// [XML 1.0, section 2.11](https://www.w3.org/TR/xml/#sec-line-ends) requires this conversion.
    pub fn write_label_map(
        &self,
        out: impl AsRef<Path>,
        name: &str,
        table: &[Label],
        values: &[f32],
    ) -> Result<()> {
        let maps = Maps::Labels {
            names: vec![name.to_owned()],
            tables: vec![table.to_vec()],
        };
        self.write_map(out.as_ref(), maps, values)
    }

    fn write_map(&self, out: &Path, maps: Maps, values: &[f32]) -> Result<()> {
        if values.len() != self.rows {
            return Err(failed(format!(
                "The map has {} values, but the file has {} rows",
                values.len(),
                self.rows
            )));
        }
        Self::create(out, &self.specification_with_maps(maps), values).map(drop)
    }

    /// Writes a version 2 matrix and reopens it for reading.
    ///
    /// `values` is row-major: the value for row `row` and column `column` is at
    /// `row * columns + column`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed) when:
    ///
    /// - `values` is empty or does not hold one value per row and column
    /// - a brain model is empty or repeats a vertex, or two rows use the same voxel
    /// - a vertex or voxel index is outside its surface or volume
    /// - a structure name is unknown to CiftiLib, or two surface models or two voxel models use the
    ///   same structure
    /// - a voxel model lacks [`Specification::volume_affine`] or [`Specification::volume_shape`]
    /// - [`Specification::volume_affine`] is not finite or not invertible, also after rounding, or
    ///   its last row is not `0 0 0 1`
    /// - the start of a series is not finite, or its step is not finite and positive
    /// - the number of label tables differs from the number of label map names
    /// - a label map breaks a rule of [`write_label_map`](Self::write_label_map)
    /// - a map or label name contains a character that
    ///   [XML 1.0, section 2.2](https://www.w3.org/TR/xml/#charsets) does not allow
    /// - the path ends in `.gz`, is not valid UTF-8 or already exists, or the file cannot be
    ///   written
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::{BrainModelSpecification, DenseCifti, Maps, Specification};
    ///
    /// // Thickness of vertices 0 and 2 of a surface with 3 vertices.
    /// let spec = Specification {
    ///     brain_models: vec![BrainModelSpecification::Surface {
    ///         structure: "CIFTI_STRUCTURE_CORTEX_LEFT".into(),
    ///         vertices: vec![0, 2],
    ///         vertex_count: 3,
    ///     }],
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
    ///
    /// assert_eq!(image.maps().names(), ["thickness"]);
    /// assert_eq!(image.read_column(0)?, [2.5, 3.0]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Output file
    ///
    /// End the name in `.dtseries.nii` for a series, `.dscalar.nii` for scalar maps or
    /// `.dlabel.nii` for label maps. If the extension does not match the kind of columns, CiftiLib
    /// prints a warning to standard error. An existing file stays unchanged. A failed write can
    /// leave a partial file.
    ///
    /// # Text
    ///
    /// In a name, a carriage return reads back as a line feed. A carriage return and a line feed
    /// read back as one line feed.
    /// [XML 1.0, section 2.11](https://www.w3.org/TR/xml/#sec-line-ends) requires this conversion.
    pub fn create(path: impl AsRef<Path>, spec: &Specification, values: &[f32]) -> Result<Self> {
        let path = path.as_ref();
        if let Some(matrix) = &spec.volume_affine {
            validate_affine(matrix)?;
            let rounded = matrix.map(|row| row.map(|value| f64::from(value as f32)));
            validate_affine(&rounded)?;
        }
        let mut rows = 0usize;
        for model in &spec.brain_models {
            let count = match model {
                BrainModelSpecification::Surface {
                    vertices,
                    vertex_count,
                    ..
                } => {
                    if *vertex_count == 0 || vertices.iter().any(|&v| v >= *vertex_count) {
                        return Err(failed("Surface indices exceed the surface size"));
                    }
                    let unique: std::collections::BTreeSet<_> = vertices.iter().collect();
                    if unique.len() != vertices.len() {
                        return Err(failed("Duplicate surface vertex"));
                    }
                    vertices.len()
                }
                BrainModelSpecification::Voxels { voxels, .. } => {
                    let shape = spec.volume_shape.ok_or_else(|| {
                        failed("Voxel models require Specification::volume_shape")
                    })?;
                    if spec.volume_affine.is_none() {
                        return Err(failed("Voxel models require Specification::volume_affine"));
                    }
                    if let Some(voxel) = voxels
                        .iter()
                        .find(|voxel| voxel.iter().zip(shape).any(|(&index, size)| index >= size))
                    {
                        return Err(failed(format!(
                            "Voxel {voxel:?} is outside the volume shape {shape:?}"
                        )));
                    }
                    voxels.len()
                }
            };
            if count == 0 {
                return Err(failed("Brain models must be nonempty"));
            }
            rows = rows
                .checked_add(count)
                .ok_or_else(|| failed("Brain-model size overflow"))?;
        }
        let columns = match &spec.maps {
            Maps::Series { start, step, count } => {
                if !start.is_finite() || !step.is_finite() || *step <= 0.0 {
                    return Err(failed(
                        "A series requires a finite start and a finite positive step",
                    ));
                }
                *count
            }
            Maps::Scalars { names } => names.len(),
            Maps::Labels { names, tables } => {
                if names.len() != tables.len()
                    || values.iter().any(|v| !v.is_finite() || v.fract() != 0.0)
                {
                    return Err(failed(
                        "Label maps require integer values and one table per map",
                    ));
                }
                for (i, table) in tables.iter().enumerate() {
                    let map = values.iter().skip(i).step_by(names.len().max(1)).copied();
                    validate_labels(table, map)?;
                }
                names.len()
            }
        };
        if rows == 0 || columns == 0 || rows.checked_mul(columns) != Some(values.len()) {
            return Err(failed("CIFTI values do not match the declared axes"));
        }
        CiftiFile::write(path, spec, values)?;
        // Rounding in the file can give a value that is not finite or a matrix without an inverse.
        let image = Self::open(path)?;
        if let Some(matrix) = &image.geometry.volume_affine {
            validate_affine(matrix)?;
        }
        Ok(image)
    }

    /// Returns a specification with this file's brain models and geometry, and `maps` as columns.
    fn specification_with_maps(&self, maps: Maps) -> Specification {
        let brain_models = self.brain_models.iter().map(|model| {
            let structure = model.structure.clone();
            let mut vertices = Vec::new();
            let mut voxels = Vec::new();
            for grayordinate in &self.grayordinates[model.offset..model.offset + model.count] {
                match grayordinate {
                    Grayordinate::Vertex { vertex, .. } => vertices.push(*vertex),
                    Grayordinate::Voxel(voxel) => voxels.push(*voxel),
                }
            }
            match model.kind {
                BrainModelKind::Surface { vertex_count } => BrainModelSpecification::Surface {
                    structure,
                    vertices,
                    vertex_count,
                },
                BrainModelKind::Voxels => BrainModelSpecification::Voxels { structure, voxels },
            }
        });
        Specification {
            brain_models: brain_models.collect(),
            maps,
            volume_affine: self.geometry.volume_affine,
            volume_shape: self.geometry.volume_shape,
        }
    }
}
