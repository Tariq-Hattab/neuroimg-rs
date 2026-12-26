// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::bindings::neuroimg_nifti_write;
use crate::Result;
use crate::error::failed;
use crate::io::bridge::{check_status, path_to_c_string, to_i64};
use std::path::Path;

pub(in crate::nifti) fn write_volume(
    path: &Path,
    volume: &crate::Volume,
    version: crate::nifti::Version,
    affine: Option<&[[f64; 4]; 4]>,
) -> Result<()> {
    use crate::volume::{ReferenceSpace, VoxelType};
    if volume.spacing.len() != volume.dims.len() {
        return Err(failed("NIfTI requires one spacing value per axis"));
    }
    // These are the NIfTI datatype codes from `nifti1.h`.
    let dtype = match volume.voxel_type {
        VoxelType::U8 => 2,
        VoxelType::I16 => 4,
        VoxelType::I32 => 8,
        VoxelType::F32 => 16,
        VoxelType::F64 => 64,
        VoxelType::I8 => 256,
        VoxelType::U16 => 512,
        VoxelType::U32 => 768,
        VoxelType::I64 => 1024,
        VoxelType::U64 => 1280,
        _ => return Err(failed("Unsupported NIfTI voxel type")),
    };
    // These are the NIfTI `xform` codes from `nifti1.h`. The bridge uses 0 without an affine.
    let sform_code = match volume.geometry.reference {
        None | Some(ReferenceSpace::Scanner) => 1,
        Some(ReferenceSpace::Aligned) => 2,
        Some(ReferenceSpace::Talairach) => 3,
        Some(ReferenceSpace::Mni152) => 4,
        Some(ReferenceSpace::OtherTemplate) => 5,
    };
    let dimensions = volume
        .dims
        .iter()
        .map(|&size| to_i64(size))
        .collect::<Result<Vec<_>>>()?;
    let scale = volume.scale.unwrap_or(crate::volume::Scale {
        slope: 1.,
        intercept: 0.,
    });
    let path = path_to_c_string(path)?;
    // SAFETY: the bridge reads one length and one spacing value per dimension, and both arrays have
    // them. The affine is null or holds 16 values, and the byte count is the length of the data
    // slice. Every buffer outlives the call.
    unsafe {
        check_status(neuroimg_nifti_write(
            path.as_ptr(),
            match version {
                crate::nifti::Version::One => 1,
                crate::nifti::Version::Two => 2,
            },
            dtype,
            dimensions.as_ptr(),
            i32::try_from(dimensions.len()).map_err(failed)?,
            volume.spacing.as_ptr(),
            affine.map_or(std::ptr::null(), |matrix| matrix.as_ptr().cast()),
            sform_code,
            scale.slope,
            scale.intercept,
            volume.data.as_ptr().cast(),
            to_i64(volume.data.len())?,
        ))
    }
}
