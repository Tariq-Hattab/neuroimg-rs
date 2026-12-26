// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Decompresses gzip, zlib and bzip2 data.

use std::io::Read;

use crate::VolumeResult;
use crate::volume::malformed;

fn decompress(reader: impl Read, what: &str) -> VolumeResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut reader = reader;
    reader
        .read_to_end(&mut out)
        .map_err(|error| malformed(format!("{what} data does not decompress: {error}")))?;
    Ok(out)
}

/// Returns whether `bytes` start another stream, even with one damaged `signature` byte.
///
/// A caller that ignored a damaged stream as extra bytes could return wrong voxels.
fn is_stream_start(bytes: &[u8], signature: [u8; 3]) -> bool {
    let matching = bytes
        .iter()
        .zip(signature)
        .filter(|(byte, expected)| **byte == *expected)
        .count();
    matching * 2 > bytes.len().min(signature.len())
}

/// Decompresses the gzip streams at the start of `bytes` and ignores what follows them.
pub(crate) fn decompress_gzip(mut bytes: &[u8]) -> VolumeResult<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        let mut stream = flate2::bufread::GzDecoder::new(bytes);
        data.append(&mut decompress(&mut stream, "gzip")?);
        bytes = stream.into_inner();
        if !is_stream_start(bytes, [0x1f, 0x8b, 8]) {
            return Ok(data);
        }
    }
}

pub(crate) fn decompress_zlib(bytes: &[u8]) -> VolumeResult<Vec<u8>> {
    decompress(flate2::read::ZlibDecoder::new(bytes), "zlib")
}

/// Decompresses the bzip2 streams at the start of `bytes` and ignores what follows them.
pub(crate) fn decompress_bzip2(mut bytes: &[u8]) -> VolumeResult<Vec<u8>> {
    let mut data = Vec::new();
    loop {
        let mut stream = bzip2::bufread::BzDecoder::new(bytes);
        data.append(&mut decompress(&mut stream, "bzip2")?);
        bytes = stream.into_inner();
        if !is_stream_start(bytes, *b"BZh") {
            return Ok(data);
        }
    }
}
