// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds printable strings in header bytes, and builds the text fields of a header.
//!
//! It also reads the extensions of Neuroimaging Informatics Technology Initiative (NIfTI) files.

use serde::Serialize;

use crate::volume::{Extension, TextField};

/// Maximum bytes that one scan for [`HeaderReport::strings`](crate::volume::HeaderReport::strings) covers.
///
/// Scans of extension payloads have no limit.
pub(crate) const MAX_SCAN_BYTES: usize = 16 * 1024 * 1024;

/// Maximum strings reported for each extension payload.
const MAX_PAYLOAD_STRINGS: usize = 500;

/// A string of printable ASCII characters and where it starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct FoundString {
    /// The byte offset of the first character of `text`.
    ///
    /// In [`HeaderReport::strings`](crate::volume::HeaderReport::strings) it counts from the start of the
    /// file after gzip decompression. In [`Extension::strings`] it counts from the payload start.
    pub offset: u64,
    /// The string, without leading and trailing spaces.
    pub text: String,
}

/// Finds the printable ASCII strings of at least four characters in `bytes[..limit]`.
///
/// Four is also the default minimum of the GNU `strings` tool.
pub(crate) fn find_strings(bytes: &[u8], limit: usize) -> Vec<FoundString> {
    let mut found = Vec::new();
    let mut start = 0;
    let end = bytes.len().min(limit);
    // The zero byte chained at the end closes a string that reaches the limit.
    for (index, byte) in bytes[..end].iter().enumerate().chain([(end, &0)]) {
        if (32..127).contains(byte) {
            continue;
        }
        let run = &bytes[start..index];
        let leading = run.iter().take_while(|&&byte| byte == b' ').count();
        let text = String::from_utf8_lossy(run).trim().to_owned();
        if text.len() >= 4 {
            found.push(FoundString {
                offset: (start + leading) as u64,
                text,
            });
        }
        start = index + 1;
    }
    found
}

/// Reads a field in which the format permits arbitrary text.
pub(crate) fn read_free_text_field(name: &str, bytes: &[u8]) -> TextField {
    read_text_field(name, bytes, true)
}

/// Reads a field whose text the format defines, such as the NIfTI `magic`.
pub(crate) fn read_format_defined_text_field(name: &str, bytes: &[u8]) -> TextField {
    read_text_field(name, bytes, false)
}

/// Drops trailing NUL padding from a character field and keeps all other bytes.
///
/// Text after a NUL is still in the file. The function keeps it and sets `hidden_after_nul`.
fn read_text_field(name: &str, bytes: &[u8], free_text: bool) -> TextField {
    let end = bytes
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |last| last + 1);
    let raw = bytes[..end].to_vec();
    let value = raw
        .iter()
        .map(|&byte| {
            if (32..127).contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("\\x{byte:02x}")
            }
        })
        .collect();
    TextField {
        name: name.to_owned(),
        value,
        hidden_after_nul: raw.contains(&0),
        raw,
        free_text,
    }
}

/// Returns the name of a NIfTI extension code, from the `NIFTI_ECODE` list in `nifti2_io.h`.
///
/// That list marks code 36 as unassigned, waiting for Agilent `procpar`.
fn extension_name(code: i32) -> &'static str {
    match code {
        0 => "ignore",
        2 => "DICOM",
        4 => "AFNI",
        6 => "comment",
        8 => "XCEDE",
        10 => "JIM dimension info",
        12 => "workflow fwds",
        14 => "FreeSurfer",
        16 => "Python pickle",
        18 => "MIND ident",
        20 => "b-value",
        22 => "spherical direction",
        24 => "DT component",
        26 => "SHC degree order",
        28 => "VoxBo",
        30 => "Caret",
        32 => "CIFTI",
        34 => "variable frame timing",
        36 => "Agilent procpar",
        38 => "eval",
        40 => "MATLAB",
        42 => "Quantiphyse",
        44 => "MRS",
        _ => "unregistered",
    }
}

/// Scans the payload of one NIfTI extension for strings and for a Digital Imaging and
/// Communications in Medicine (DICOM) data set.
pub(crate) fn scan_extension(index: usize, esize: i32, ecode: i32, payload: &[u8]) -> Extension {
    let mut strings = find_strings(payload, payload.len());
    let total = strings.len();
    strings.truncate(MAX_PAYLOAD_STRINGS);
    // DICOM Part 10 puts `DICM` at byte 128. Code 2 is for raw DICOM attributes, which can lack it.
    let has_dicm_marker = strings.iter().any(|found| found.text.contains("DICM"))
        || payload.get(128..132) == Some(b"DICM".as_slice());
    Extension {
        index,
        esize,
        ecode,
        ecode_name: extension_name(ecode).to_owned(),
        total_strings: (total > strings.len()).then_some(total),
        strings,
        looks_like_dicom: ecode == 2 || has_dicm_marker,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_point_past_leading_spaces() {
        let found = find_strings(b"\0\0  Name\0abc\0Long text", 100);
        assert_eq!(
            found,
            [
                FoundString {
                    offset: 4,
                    text: "Name".into()
                },
                FoundString {
                    offset: 13,
                    text: "Long text".into()
                }
            ]
        );
    }

    #[test]
    fn the_scan_stops_at_the_limit() {
        assert!(find_strings(b"abcdefgh", 3).is_empty());
    }

    #[test]
    fn text_after_a_nul_is_kept_and_flagged() {
        let field = read_free_text_field("descrip", b"clean\0Name\0\0\0");
        assert_eq!(field.value, "clean\\x00Name");
        assert!(field.hidden_after_nul);
        assert!(!read_free_text_field("descrip", b"clean\0\0").hidden_after_nul);
    }

    #[test]
    fn a_payload_of_exactly_132_bytes_with_the_dicm_marker_is_dicom() {
        let mut payload = vec![0; 132];
        payload[128..].copy_from_slice(b"DICM");
        assert!(scan_extension(0, 148, 6, &payload).looks_like_dicom);
    }
}
