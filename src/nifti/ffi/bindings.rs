// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{c_char, c_void};

unsafe extern "C" {
    pub(super) fn neuroimg_nifti_write(
        path: *const c_char,
        version: i32,
        dtype: i16,
        dims: *const i64,
        dimension_count: i32,
        spacing: *const f64,
        affine: *const f64,
        sform_code: i32,
        slope: f64,
        intercept: f64,
        data: *const c_void,
        bytes: i64,
    ) -> i32;
}
