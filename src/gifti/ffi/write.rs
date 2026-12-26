// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::bindings::{
    MetadataSection, neuroimg_gifti_add_coordinate_system, neuroimg_gifti_builder,
    neuroimg_gifti_set_metadata, neuroimg_gifti_write,
};
use super::handle::GiftiFile;
use crate::{
    Result,
    error::failed,
    io::bridge::{check_status, path_to_c_string, to_c_string, to_i64},
};
use std::{ffi::CString, path::Path};

/// Returns text that `gifti_clib` can write inside a character data (CDATA) section without
/// escaping it.
///
/// `]]>` ends a section, so two sections share its characters.
fn to_cdata_text(text: &str) -> Result<CString> {
    to_c_string(&text.replace("]]>", "]]]]><![CDATA[>"))
}

/// The writer compresses both arrays.
pub(in crate::gifti) fn write_surface(path: &Path, surface: &crate::gifti::Surface) -> Result<()> {
    let triangles = surface
        .triangles
        .iter()
        .flatten()
        .map(|&v| i32::try_from(v).map_err(failed))
        .collect::<Result<Vec<_>>>()?;
    // SAFETY: both arrays hold three values for each counted item. The bridge copies them.
    let pointer = unsafe {
        neuroimg_gifti_builder(
            surface.vertices.as_ptr().cast(),
            to_i64(surface.vertices.len())?,
            triangles.as_ptr(),
            to_i64(surface.triangles.len())?,
        )
    };
    // SAFETY: the builder just returned this handle and only this value will close it.
    let image = unsafe { GiftiFile::from_builder(pointer)? };
    for (section, metadata) in [
        (MetadataSection::File, &surface.metadata),
        (MetadataSection::Pointset, &surface.pointset_metadata),
        (MetadataSection::Triangles, &surface.triangle_metadata),
    ] {
        for (key, value) in metadata {
            let key = to_cdata_text(key)?;
            let value = to_cdata_text(value)?;
            // SAFETY: `image` keeps the handle open, and the bridge copies both strings.
            unsafe {
                check_status(neuroimg_gifti_set_metadata(
                    image.as_ptr(),
                    section as i32,
                    key.as_ptr(),
                    value.as_ptr(),
                ))?;
            }
        }
    }
    for system in &surface.coordinate_systems {
        let data_space = to_cdata_text(&system.data_space)?;
        let transformed_space = to_cdata_text(&system.transformed_space)?;
        // SAFETY: `image` keeps the handle open. The bridge copies both strings and the 16 matrix
        // values.
        unsafe {
            check_status(neuroimg_gifti_add_coordinate_system(
                image.as_ptr(),
                data_space.as_ptr(),
                transformed_space.as_ptr(),
                system.transform.as_ptr().cast(),
            ))?;
        }
    }
    let path = path_to_c_string(path)?;
    // SAFETY: `image` keeps the handle open, and the path outlives the call.
    unsafe { check_status(neuroimg_gifti_write(image.as_ptr(), path.as_ptr())) }
}
