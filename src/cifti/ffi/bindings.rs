// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{c_char, c_void};

unsafe extern "C" {
    pub(super) fn neuroimg_cifti_open(path: *const c_char) -> *mut c_void;
    pub(super) fn neuroimg_cifti_close(file: *mut c_void);
    // Dimension 0 is the column count and dimension 1 is the row count.
    pub(super) fn neuroimg_cifti_dimension(file: *mut c_void, dimension: i32) -> i64;
    pub(super) fn neuroimg_cifti_read_rows(
        file: *mut c_void,
        start: i64,
        count: i64,
        output: *mut f32,
    ) -> i32;
    pub(super) fn neuroimg_cifti_read_column(
        file: *mut c_void,
        column: i64,
        output: *mut f32,
    ) -> i32;
    pub(super) fn neuroimg_cifti_model_count(file: *mut c_void) -> i64;
    // Returns the structure name. A voxel model sets `surface_vertex_count` to 0.
    // A returned string stays valid until the next call on this thread that returns one.
    pub(super) fn neuroimg_cifti_model_info(
        file: *mut c_void,
        index: i64,
        offset: *mut i64,
        count: *mut i64,
        surface_vertex_count: *mut i64,
    ) -> *const c_char;
    // Writes one vertex index per surface location, or three voxel indices per voxel location.
    pub(super) fn neuroimg_cifti_model_locations(
        file: *mut c_void,
        index: i64,
        coordinates: *mut i64,
    ) -> i32;
    // Returns 1 when the file has volume geometry, 0 when it has none and -1 after an error.
    pub(super) fn neuroimg_cifti_volume_space(
        file: *mut c_void,
        affine: *mut f64,
        dimensions: *mut i64,
    ) -> i32;
    // Returns one of the `MAP_KIND_` constants, or -1 after an error.
    pub(super) fn neuroimg_cifti_map_kind(file: *mut c_void) -> i32;
    pub(super) fn neuroimg_cifti_series(file: *mut c_void, start: *mut f64, step: *mut f64) -> i32;
    pub(super) fn neuroimg_cifti_map_name(file: *mut c_void, index: i64) -> *const c_char;
    // Returns the key count, and copies the keys only when `keys` is not null.
    pub(super) fn neuroimg_cifti_label_keys(
        file: *mut c_void,
        map: i64,
        keys: *mut i32,
        capacity: i64,
    ) -> i64;
    pub(super) fn neuroimg_cifti_label(
        file: *mut c_void,
        map: i64,
        key: i32,
        rgba: *mut f32,
    ) -> *const c_char;
    // Returns an empty handle for the functions that add models and maps before
    // `neuroimg_cifti_write`.
    pub(super) fn neuroimg_cifti_builder() -> *mut c_void;
    pub(super) fn neuroimg_cifti_add_surface(
        file: *mut c_void,
        name: *const c_char,
        surface_vertex_count: i64,
        vertices: *const i64,
        count: i64,
    ) -> i32;
    pub(super) fn neuroimg_cifti_set_volume_space(
        file: *mut c_void,
        affine: *const f64,
        dimensions: *const i64,
    ) -> i32;
    pub(super) fn neuroimg_cifti_add_voxels(
        file: *mut c_void,
        name: *const c_char,
        voxels: *const i64,
        count: i64,
    ) -> i32;
    pub(super) fn neuroimg_cifti_set_maps(
        file: *mut c_void,
        kind: i32,
        count: i64,
        start: f64,
        step: f64,
    ) -> i32;
    pub(super) fn neuroimg_cifti_set_map_name(
        file: *mut c_void,
        index: i64,
        name: *const c_char,
    ) -> i32;
    pub(super) fn neuroimg_cifti_add_label(
        file: *mut c_void,
        map: i64,
        key: i32,
        name: *const c_char,
        rgba: *const f32,
    ) -> i32;
    pub(super) fn neuroimg_cifti_write(
        file: *mut c_void,
        path: *const c_char,
        values: *const f32,
    ) -> i32;
}

// Map kinds. The values match `MapKind` in `src/cifti/ffi/bridge.cxx`.
pub(super) const MAP_KIND_SERIES: i32 = 1;
pub(super) const MAP_KIND_SCALARS: i32 = 2;
pub(super) const MAP_KIND_LABELS: i32 = 3;
