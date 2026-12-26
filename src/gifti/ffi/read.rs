// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::bindings::{
    MetadataSection, neuroimg_gifti_coordinate_system, neuroimg_gifti_coordinate_system_count,
    neuroimg_gifti_metadata, neuroimg_gifti_metadata_count, neuroimg_gifti_point_count,
    neuroimg_gifti_points, neuroimg_gifti_triangle_count, neuroimg_gifti_triangles,
};
use super::handle::GiftiFile;
use crate::{
    Result,
    error::failed,
    io::bridge::{check_status, checked_count, copy_c_string, to_i64, to_usize},
};
use std::{collections::BTreeMap, path::Path, ptr};

impl GiftiFile {
    fn triangles(&self) -> Result<Vec<[usize; 3]>> {
        // SAFETY: `self` keeps the handle open.
        let triangle_count =
            checked_count(unsafe { neuroimg_gifti_triangle_count(self.as_ptr()) })?;
        let index_count = triangle_count
            .checked_mul(3)
            .ok_or_else(|| failed("Triangle count overflow"))?;
        let mut values = vec![0i64; index_count];
        // SAFETY: `self` keeps the handle open, and the buffer holds three values per triangle.
        unsafe {
            check_status(neuroimg_gifti_triangles(self.as_ptr(), values.as_mut_ptr()))?;
        }
        let (triangles, _) = values.as_chunks::<3>();
        triangles
            .iter()
            .map(|&[a, b, c]| Ok([to_usize(a)?, to_usize(b)?, to_usize(c)?]))
            .collect()
    }

    fn metadata(&self, section: MetadataSection) -> Result<BTreeMap<String, String>> {
        let section = section as i32;
        // SAFETY: `self` keeps the handle open, so the returned strings stay valid while they are
        // copied. `key` is null until a successful call sets it.
        unsafe {
            let entries = checked_count(neuroimg_gifti_metadata_count(self.as_ptr(), section))?;
            let mut metadata = BTreeMap::new();
            for entry in 0..entries {
                let mut key = ptr::null();
                let value =
                    neuroimg_gifti_metadata(self.as_ptr(), section, to_i64(entry)?, &mut key);
                let value = copy_c_string(value)?;
                let key = copy_c_string(key)?;
                if metadata.insert(key, value).is_some() {
                    return Err(failed("Duplicate GIFTI metadata key"));
                }
            }
            Ok(metadata)
        }
    }
}

/// A triangle array can exist without a pointset.
pub(in crate::gifti) fn read_triangles(path: &Path) -> Result<Vec<[usize; 3]>> {
    GiftiFile::open(path)?.triangles()
}

pub(in crate::gifti) fn read_surface(path: &Path) -> Result<crate::gifti::Surface> {
    use crate::gifti::{CoordinateSystem, Surface};
    let image = GiftiFile::open(path)?;
    // SAFETY: `image` keeps the handle open, so the returned strings stay valid while they are
    // copied. The vertex buffer holds three values per point, and each transform holds 16 values.
    unsafe {
        let vertex_count = checked_count(neuroimg_gifti_point_count(image.as_ptr()))?;
        let mut vertices = vec![[0f32; 3]; vertex_count];
        check_status(neuroimg_gifti_points(
            image.as_ptr(),
            vertices.as_mut_ptr().cast(),
        ))?;
        let system_count = checked_count(neuroimg_gifti_coordinate_system_count(image.as_ptr()))?;
        let mut coordinate_systems = Vec::with_capacity(system_count);
        for i in 0..system_count {
            let mut data_space = ptr::null();
            let mut transformed_space = ptr::null();
            let mut transform = [[0f64; 4]; 4];
            check_status(neuroimg_gifti_coordinate_system(
                image.as_ptr(),
                to_i64(i)?,
                &mut data_space,
                &mut transformed_space,
                transform.as_mut_ptr().cast(),
            ))?;
            coordinate_systems.push(CoordinateSystem {
                data_space: copy_c_string(data_space)?,
                transformed_space: copy_c_string(transformed_space)?,
                transform,
            });
        }
        Ok(Surface {
            vertices,
            triangles: image.triangles()?,
            coordinate_systems,
            metadata: image.metadata(MetadataSection::File)?,
            pointset_metadata: image.metadata(MetadataSection::Pointset)?,
            triangle_metadata: image.metadata(MetadataSection::Triangles)?,
        })
    }
}
