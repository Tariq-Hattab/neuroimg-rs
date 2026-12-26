// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::bindings::{neuroimg_cifti_close, neuroimg_cifti_open};
use crate::{
    Result,
    error::failed,
    io::bridge::{last_error, path_to_c_string},
};
use std::{
    ffi::c_void,
    path::Path,
    ptr::NonNull,
    sync::{Arc, Mutex},
};

/// A pointer from `neuroimg_cifti_open` or `neuroimg_cifti_builder`, closed on drop.
struct CiftiHandle(NonNull<c_void>);
// SAFETY: the handle refers to heap memory and an open file, and neither is tied to a thread.
// The mutex in `CiftiFile` lets one thread at a time use it, and the last `Arc` drops it.
// Error text is thread-local, and `last_error` reads it on the thread that made the call.
unsafe impl Send for CiftiHandle {}
impl Drop for CiftiHandle {
    fn drop(&mut self) {
        // SAFETY: the pointer came from the bridge, and only this drop closes it.
        unsafe {
            neuroimg_cifti_close(self.0.as_ptr());
        }
    }
}
/// Clones share one handle, which a mutex gives to one thread at a time.
#[derive(Clone)]
pub(in crate::cifti) struct CiftiFile(Arc<Mutex<CiftiHandle>>);
impl std::fmt::Debug for CiftiFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CiftiFile").finish_non_exhaustive()
    }
}

impl CiftiFile {
    /// Wraps a handle that drop closes, or returns the bridge error for null.
    ///
    /// # Safety
    ///
    /// A non-null `pointer` must come from `neuroimg_cifti_open` or `neuroimg_cifti_builder`, and
    /// no other code may close it.
    pub(super) unsafe fn from_pointer(pointer: *mut c_void) -> Result<Self> {
        Ok(Self(Arc::new(Mutex::new(CiftiHandle(
            NonNull::new(pointer).ok_or_else(last_error)?,
        )))))
    }
    pub fn open(path: &Path) -> Result<Self> {
        let path = path_to_c_string(path)?;
        // SAFETY: the path is a NUL-terminated string that outlives the call, and only the returned
        // value holds the new handle.
        unsafe { Self::from_pointer(neuroimg_cifti_open(path.as_ptr())) }
    }
    /// Calls `function` with the open handle while this thread holds the lock.
    pub(super) fn with_locked_handle<T>(
        &self,
        function: impl FnOnce(*mut c_void) -> Result<T>,
    ) -> Result<T> {
        let handle = self
            .0
            .lock()
            .map_err(|_| failed("CIFTI file lock is poisoned"))?;
        function(handle.0.as_ptr())
    }
}
