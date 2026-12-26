// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::bindings::{
    MAP_KIND_LABELS, MAP_KIND_SCALARS, MAP_KIND_SERIES, neuroimg_cifti_dimension,
    neuroimg_cifti_label, neuroimg_cifti_label_keys, neuroimg_cifti_map_kind,
    neuroimg_cifti_map_name, neuroimg_cifti_model_count, neuroimg_cifti_model_info,
    neuroimg_cifti_model_locations, neuroimg_cifti_read_column, neuroimg_cifti_read_rows,
    neuroimg_cifti_series, neuroimg_cifti_volume_space,
};
use super::handle::CiftiFile;
use crate::{
    Result,
    cifti::{BrainModel, BrainModelKind, Geometry, Grayordinate, Label, Maps},
    error::failed,
    io::bridge::{check_status, checked_count, copy_c_string, last_error, to_i64, to_usize},
};
use std::{collections::BTreeMap, ptr};

/// One grayordinate per row and one map or time point per column.
pub(in crate::cifti) struct MatrixAxes {
    pub rows: usize,
    pub columns: usize,
    pub brain_models: Vec<BrainModel>,
    pub grayordinates: Vec<Grayordinate>,
    pub maps: Maps,
    pub geometry: Geometry,
}
impl CiftiFile {
    /// Reads the matrix dimensions, brain models, volume geometry and map axis.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Failed`] when one of these parts is invalid, the map axis is not a series,
    /// scalars or labels, or a series is not in seconds.
    pub fn read_axes(&self) -> Result<MatrixAxes> {
        self.with_locked_handle(|file| {
            // SAFETY: `with_locked_handle` keeps the handle locked and open. Each output pointer
            // refers to a live variable or to a buffer sized from the counts that the file reports.
            // Each returned string is copied before the next bridge call.
            unsafe {
                let (columns, rows) = (
                    checked_count(neuroimg_cifti_dimension(file, 0))?,
                    checked_count(neuroimg_cifti_dimension(file, 1))?,
                );
                let mut brain_models = Vec::new();
                let mut grayordinates = Vec::with_capacity(rows);
                let mut vertex_counts = BTreeMap::new();
                for i in 0..checked_count(neuroimg_cifti_model_count(file))? {
                    let (mut offset, mut location_count, mut surface_vertex_count) = (0, 0, 0);
                    let name = copy_c_string(neuroimg_cifti_model_info(
                        file,
                        to_i64(i)?,
                        &mut offset,
                        &mut location_count,
                        &mut surface_vertex_count,
                    ))?;
                    let location_count = to_usize(location_count)?;
                    let offset = to_usize(offset)?;
                    if offset != grayordinates.len() || location_count > rows.saturating_sub(offset)
                    {
                        return Err(failed("Noncontiguous brain-model intervals"));
                    }
                    let indices_per_location = if surface_vertex_count > 0 { 1 } else { 3 };
                    let coordinate_count = location_count
                        .checked_mul(indices_per_location)
                        .ok_or_else(|| failed("Coordinate count overflow"))?;
                    let mut coordinates = vec![0i64; coordinate_count];
                    check_status(neuroimg_cifti_model_locations(
                        file,
                        to_i64(i)?,
                        coordinates.as_mut_ptr(),
                    ))?;
                    let kind = if surface_vertex_count > 0 {
                        let vertex_count = to_usize(surface_vertex_count)?;
                        vertex_counts.insert(name.clone(), vertex_count);
                        for vertex in coordinates {
                            grayordinates.push(Grayordinate::Vertex {
                                structure: name.clone(),
                                vertex: to_usize(vertex)?,
                            });
                        }
                        BrainModelKind::Surface { vertex_count }
                    } else {
                        let (voxels, _) = coordinates.as_chunks::<3>();
                        for &[x, y, z] in voxels {
                            grayordinates.push(Grayordinate::Voxel([
                                to_usize(x)?,
                                to_usize(y)?,
                                to_usize(z)?,
                            ]));
                        }
                        BrainModelKind::Voxels
                    };
                    brain_models.push(BrainModel {
                        structure: name,
                        offset,
                        count: location_count,
                        kind,
                    });
                }
                if grayordinates.len() != rows {
                    return Err(failed("Brain models do not cover the matrix"));
                }

                let mut affine = [0f64; 16];
                let mut shape = [0i64; 3];
                let volume =
                    neuroimg_cifti_volume_space(file, affine.as_mut_ptr(), shape.as_mut_ptr());
                if volume < 0 {
                    return Err(last_error());
                }
                let geometry = Geometry {
                    volume_affine: if volume == 1 {
                        Some(std::array::from_fn(|r| {
                            std::array::from_fn(|c| affine[r * 4 + c])
                        }))
                    } else {
                        None
                    },
                    volume_shape: if volume == 1 {
                        Some([
                            to_usize(shape[0])?,
                            to_usize(shape[1])?,
                            to_usize(shape[2])?,
                        ])
                    } else {
                        None
                    },
                    vertex_counts,
                };

                let maps = match neuroimg_cifti_map_kind(file) {
                    MAP_KIND_SERIES => {
                        let (mut start, mut step) = (0., 0.);
                        check_status(neuroimg_cifti_series(file, &mut start, &mut step))?;
                        Maps::Series {
                            start,
                            step,
                            count: columns,
                        }
                    }
                    kind @ (MAP_KIND_SCALARS | MAP_KIND_LABELS) => {
                        let mut names = Vec::with_capacity(columns);
                        let mut tables = Vec::new();
                        for i in 0..columns {
                            names.push(copy_c_string(neuroimg_cifti_map_name(file, to_i64(i)?))?);
                            if kind == MAP_KIND_LABELS {
                                // The first call only counts the keys and the second copies them.
                                let key_count = checked_count(neuroimg_cifti_label_keys(
                                    file,
                                    to_i64(i)?,
                                    ptr::null_mut(),
                                    0,
                                ))?;
                                let mut keys = vec![0; key_count];
                                let copied = checked_count(neuroimg_cifti_label_keys(
                                    file,
                                    to_i64(i)?,
                                    keys.as_mut_ptr(),
                                    to_i64(key_count)?,
                                ))?;
                                if copied != key_count {
                                    return Err(failed("Label table changed during read"));
                                }
                                let mut table = Vec::with_capacity(key_count);
                                for key in keys {
                                    let mut rgba = [0.; 4];
                                    let name = copy_c_string(neuroimg_cifti_label(
                                        file,
                                        to_i64(i)?,
                                        key,
                                        rgba.as_mut_ptr(),
                                    ))?;
                                    table.push(Label { key, name, rgba });
                                }
                                tables.push(table);
                            }
                        }
                        if kind == MAP_KIND_SCALARS {
                            Maps::Scalars { names }
                        } else {
                            Maps::Labels { names, tables }
                        }
                    }
                    _ => return Err(last_error()),
                };
                Ok(MatrixAxes {
                    rows,
                    columns,
                    brain_models,
                    grayordinates,
                    maps,
                    geometry,
                })
            }
        })
    }
    /// Reads `count` rows from row `start`, in row-major order.
    pub fn read_rows(&self, start: usize, count: usize) -> Result<Vec<f32>> {
        self.with_locked_handle(|file| {
            // SAFETY: `with_locked_handle` keeps the handle locked and open. The buffer holds
            // `count` rows with the column count of the file.
            // The bridge rejects an interval outside the matrix before it writes.
            unsafe {
                let columns = checked_count(neuroimg_cifti_dimension(file, 0))?;
                let value_count = count
                    .checked_mul(columns)
                    .ok_or_else(|| failed("CIFTI read size overflow"))?;
                let mut result = vec![0.; value_count];
                check_status(neuroimg_cifti_read_rows(
                    file,
                    to_i64(start)?,
                    to_i64(count)?,
                    result.as_mut_ptr(),
                ))?;
                Ok(result)
            }
        })
    }
    pub fn read_column(&self, column: usize) -> Result<Vec<f32>> {
        self.with_locked_handle(|file| {
            // SAFETY: `with_locked_handle` keeps the handle locked and open. The buffer holds one
            // value for each row of the file.
            // The bridge rejects a column outside the matrix before it writes.
            unsafe {
                let mut result = vec![0.; checked_count(neuroimg_cifti_dimension(file, 1))?];
                check_status(neuroimg_cifti_read_column(
                    file,
                    to_i64(column)?,
                    result.as_mut_ptr(),
                ))?;
                Ok(result)
            }
        })
    }
}
