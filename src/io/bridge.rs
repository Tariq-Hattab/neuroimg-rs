// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Converts paths, strings and errors shared by the three format bridges.

use crate::error::failed;
use crate::{Error, Result};
use std::ffi::{CStr, CString, c_char};
use std::path::Path;
// Links zlib for the downloaded C and C++ code. No Rust code here calls zlib, and `rustc` leaves
// the native library of an unused crate out of the link.
use libz_sys as _;

// Status functions return 0 on success. After an error, status and count functions return -1,
// pointer functions return null, and `neuroimg_error` has the message for this thread.
unsafe extern "C" {
    // The string stays valid until the next failed call on this thread.
    fn neuroimg_error() -> *const c_char;
}

/// Copies text into a C string, or returns an error for text with a zero byte.
pub(crate) fn to_c_string(value: &str) -> Result<CString> {
    CString::new(value).map_err(failed)
}

/// Copies a path into a UTF-8 C string, the encoding that the format libraries use.
pub(crate) fn path_to_c_string(path: &Path) -> Result<CString> {
    to_c_string(
        path.to_str()
            .ok_or_else(|| failed("Image paths must be valid UTF-8"))?,
    )
}
pub(crate) fn to_i64(value: usize) -> Result<i64> {
    i64::try_from(value).map_err(failed)
}
pub(crate) fn to_usize(value: i64) -> Result<usize> {
    usize::try_from(value).map_err(failed)
}
/// Converts the result of a bridge count function, or returns the bridge error for -1.
pub(crate) fn checked_count(value: i64) -> Result<usize> {
    if value < 0 {
        Err(last_error())
    } else {
        to_usize(value)
    }
}
/// Returns the bridge error unless a status function returned 0.
pub(crate) fn check_status(status: i32) -> Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(last_error())
    }
}
/// Copies the message of the last bridge error on this thread.
pub(crate) fn last_error() -> Error {
    // SAFETY: `neuroimg_error` returns a NUL-terminated string from thread-local storage and never
    // null. No other bridge call runs on this thread before the message is copied.
    unsafe { failed(CStr::from_ptr(neuroimg_error()).to_string_lossy()) }
}
/// Copies a string that a bridge function returned, or returns the bridge error for null.
///
/// # Safety
///
/// A non-null `pointer` must point to a NUL-terminated string that stays valid during this call.
/// A matrix string is valid until the next call on this thread that returns one.
/// A surface string is valid until its handle is changed or closed.
pub(crate) unsafe fn copy_c_string(pointer: *const c_char) -> Result<String> {
    if pointer.is_null() {
        return Err(last_error());
    }
    // SAFETY: the caller guarantees that the non-null pointer refers to a valid C string.
    unsafe { CStr::from_ptr(pointer) }
        .to_str()
        .map(str::to_owned)
        .map_err(failed)
}

/// Returns whether the text follows Extensible Markup Language (XML) 1.0, section 2.2.
pub(crate) fn is_valid_xml_text(value: &str) -> bool {
    value.chars().all(|c| {
        matches!(c, '\t' | '\r' | '\n')
            || ('\u{20}'..='\u{d7ff}').contains(&c)
            || ('\u{e000}'..='\u{fffd}').contains(&c)
            || ('\u{10000}'..='\u{10ffff}').contains(&c)
    })
}
