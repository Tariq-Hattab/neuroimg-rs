// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::bindings::{neuroimg_gifti_close, neuroimg_gifti_open};
use crate::{
    Result,
    io::bridge::{last_error, path_to_c_string},
};
use std::{ffi::c_void, path::Path, ptr::NonNull};

/// A pointer from `neuroimg_gifti_open` or `neuroimg_gifti_builder`, closed on drop.
pub(super) struct GiftiFile(NonNull<c_void>);

impl Drop for GiftiFile {
    fn drop(&mut self) {
        // SAFETY: the pointer came from the bridge, and only this drop closes it.
        unsafe {
            neuroimg_gifti_close(self.0.as_ptr());
        }
    }
}

impl GiftiFile {
    pub(super) fn open(path: &Path) -> Result<Self> {
        let path = path_to_c_string(path)?;
        // SAFETY: the path is a NUL-terminated string that outlives the call.
        let pointer = unsafe { neuroimg_gifti_open(path.as_ptr()) };
        NonNull::new(pointer).map(Self).ok_or_else(last_error)
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// # Safety
    /// The builder must return a new handle or null. Only this value may close it.
    pub(super) unsafe fn from_builder(pointer: *mut c_void) -> Result<Self> {
        NonNull::new(pointer).map(Self).ok_or_else(last_error)
    }
}
