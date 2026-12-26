// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::bindings::{
    MAP_KIND_LABELS, MAP_KIND_SCALARS, MAP_KIND_SERIES, neuroimg_cifti_add_label,
    neuroimg_cifti_add_surface, neuroimg_cifti_add_voxels, neuroimg_cifti_builder,
    neuroimg_cifti_set_map_name, neuroimg_cifti_set_maps, neuroimg_cifti_set_volume_space,
    neuroimg_cifti_write,
};
use super::handle::CiftiFile;
use crate::{
    Result,
    cifti::{BrainModelSpecification, Maps, Specification},
    error::failed,
    io::bridge::{check_status, is_valid_xml_text, path_to_c_string, to_c_string, to_i64},
};
use std::{ffi::CString, path::Path};

/// Copies a name into a C string.
///
/// Returns an error for text that Extensible Markup Language (XML) 1.0 cannot hold.
fn to_xml_string(value: &str) -> Result<CString> {
    if !is_valid_xml_text(value) {
        return Err(failed(format!(
            "The name {value:?} has a character that XML does not allow"
        )));
    }
    to_c_string(value)
}

impl CiftiFile {
    /// `values` must be in row-major order.
    pub fn write(path: &Path, spec: &Specification, values: &[f32]) -> Result<()> {
        if path.to_string_lossy().to_lowercase().ends_with(".gz") {
            return Err(failed("CIFTI output cannot end in .gz"));
        }
        let rows: usize = spec
            .brain_models
            .iter()
            .map(|model| match model {
                BrainModelSpecification::Surface { vertices, .. } => vertices.len(),
                BrainModelSpecification::Voxels { voxels, .. } => voxels.len(),
            })
            .sum();
        let map_count = match &spec.maps {
            Maps::Series { count, .. } => *count,
            Maps::Scalars { names } | Maps::Labels { names, .. } => names.len(),
        };
        if rows.checked_mul(map_count) != Some(values.len()) {
            return Err(failed("CIFTI values do not match the declared axes"));
        }
        // SAFETY: only `builder` holds the new handle.
        let builder = unsafe { Self::from_pointer(neuroimg_cifti_builder()) }?;
        let path = path_to_c_string(path)?;
        builder.with_locked_handle(|file| {
            // SAFETY: the handle stays locked and open. The bridge copies each string and array
            // during the call, and each count comes from the slice that it describes.
            // `neuroimg_cifti_write` reads rows times maps values, the length of `values`.
            unsafe {
                if let (Some(affine), Some(shape)) = (&spec.volume_affine, &spec.volume_shape) {
                    let shape = [to_i64(shape[0])?, to_i64(shape[1])?, to_i64(shape[2])?];
                    check_status(neuroimg_cifti_set_volume_space(
                        file,
                        affine.as_ptr().cast(),
                        shape.as_ptr(),
                    ))?;
                }
                for model in &spec.brain_models {
                    match model {
                        BrainModelSpecification::Surface {
                            structure,
                            vertices,
                            vertex_count,
                        } => {
                            let name = to_c_string(structure)?;
                            let vertices = vertices
                                .iter()
                                .map(|&v| to_i64(v))
                                .collect::<Result<Vec<_>>>()?;
                            check_status(neuroimg_cifti_add_surface(
                                file,
                                name.as_ptr(),
                                to_i64(*vertex_count)?,
                                vertices.as_ptr(),
                                to_i64(vertices.len())?,
                            ))?;
                        }
                        BrainModelSpecification::Voxels { structure, voxels } => {
                            let name = to_c_string(structure)?;
                            let indices = voxels
                                .as_flattened()
                                .iter()
                                .map(|&index| to_i64(index))
                                .collect::<Result<Vec<_>>>()?;
                            check_status(neuroimg_cifti_add_voxels(
                                file,
                                name.as_ptr(),
                                indices.as_ptr(),
                                to_i64(voxels.len())?,
                            ))?;
                        }
                    }
                }

                match &spec.maps {
                    Maps::Series { start, step, count } => check_status(neuroimg_cifti_set_maps(
                        file,
                        MAP_KIND_SERIES,
                        to_i64(*count)?,
                        *start,
                        *step,
                    ))?,
                    Maps::Scalars { names } | Maps::Labels { names, .. } => {
                        let labels = matches!(&spec.maps, Maps::Labels { .. });
                        check_status(neuroimg_cifti_set_maps(
                            file,
                            if labels {
                                MAP_KIND_LABELS
                            } else {
                                MAP_KIND_SCALARS
                            },
                            to_i64(names.len())?,
                            0.,
                            0.,
                        ))?;
                        for (i, name) in names.iter().enumerate() {
                            let name = to_xml_string(name)?;
                            check_status(neuroimg_cifti_set_map_name(
                                file,
                                to_i64(i)?,
                                name.as_ptr(),
                            ))?;
                        }
                        if let Maps::Labels { tables, .. } = &spec.maps {
                            for (i, table) in tables.iter().enumerate() {
                                for label in table {
                                    let name = to_xml_string(&label.name)?;
                                    check_status(neuroimg_cifti_add_label(
                                        file,
                                        to_i64(i)?,
                                        label.key,
                                        name.as_ptr(),
                                        label.rgba.as_ptr(),
                                    ))?;
                                }
                            }
                        }
                    }
                }
                check_status(neuroimg_cifti_write(file, path.as_ptr(), values.as_ptr()))
            }
        })
    }
}
