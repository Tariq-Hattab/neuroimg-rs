// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{c_char, c_void};

unsafe extern "C" {
    pub(super) fn neuroimg_gifti_open(path: *const c_char) -> *mut c_void;
    // Returns the count of the triangle array that `neuroimg_gifti_open` checked, and cannot fail.
    pub(super) fn neuroimg_gifti_triangle_count(file: *mut c_void) -> i64;
    pub(super) fn neuroimg_gifti_triangles(file: *mut c_void, output: *mut i64) -> i32;
    pub(super) fn neuroimg_gifti_point_count(file: *mut c_void) -> i64;
    pub(super) fn neuroimg_gifti_points(file: *mut c_void, output: *mut f32) -> i32;
    // `section` is a `MetadataSection`.
    pub(super) fn neuroimg_gifti_metadata_count(file: *mut c_void, section: i32) -> i64;
    // Returns the value and sets `key`. Returned strings are part of the open image.
    // They stay valid until the handle is changed or closed.
    pub(super) fn neuroimg_gifti_metadata(
        file: *mut c_void,
        section: i32,
        index: i64,
        key: *mut *const c_char,
    ) -> *const c_char;
    pub(super) fn neuroimg_gifti_coordinate_system_count(file: *mut c_void) -> i64;
    pub(super) fn neuroimg_gifti_coordinate_system(
        file: *mut c_void,
        index: i64,
        data_space: *mut *const c_char,
        transformed_space: *mut *const c_char,
        transform: *mut f64,
    ) -> i32;
    pub(super) fn neuroimg_gifti_builder(
        vertices: *const f32,
        vertex_count: i64,
        triangles: *const i32,
        triangle_count: i64,
    ) -> *mut c_void;
    pub(super) fn neuroimg_gifti_set_metadata(
        file: *mut c_void,
        section: i32,
        key: *const c_char,
        value: *const c_char,
    ) -> i32;
    pub(super) fn neuroimg_gifti_add_coordinate_system(
        file: *mut c_void,
        data_space: *const c_char,
        transformed_space: *const c_char,
        transform: *const f64,
    ) -> i32;
    pub(super) fn neuroimg_gifti_write(file: *mut c_void, path: *const c_char) -> i32;
    pub(super) fn neuroimg_gifti_close(file: *mut c_void);
}

/// Each section has a separate metadata table.
///
/// The values match `MetadataSection` in `src/gifti/ffi/bridge.cxx`.
#[derive(Clone, Copy)]
#[repr(i32)]
pub(super) enum MetadataSection {
    File = 0,
    Pointset = 1,
    Triangles = 2,
}
