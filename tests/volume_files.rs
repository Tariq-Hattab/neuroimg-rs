// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compares each bundled volume file with the values that independent readers recorded.
//!
//! `test_data/volume-lock.json` holds the values from NiBabel, pynrrd and SimpleITK.
//! Other tests check unusual and malformed headers and data files, such as those of Nearly Raw
//! Raster Data (NRRD).

use std::io::Write;
use std::path::{Path, PathBuf};

use neuroimg::volume::{self, Format, Scale, Volume, VoxelType};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn data_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("test_data")
}

/// Checks each file hash in the lock and returns the path and expected values of each volume.
fn volume_files() -> Vec<(PathBuf, Value)> {
    let lock_path = data_root().join("volume-lock.json");
    let lock: Value = serde_json::from_slice(
        &std::fs::read(&lock_path)
            .unwrap_or_else(|error| panic!("read {}: {error}", lock_path.display())),
    )
    .expect("the volume lock is JSON");
    let mut found = Vec::new();
    for source in lock["sources"].as_array().expect("sources") {
        for file in source["files"].as_array().expect("files") {
            let path = data_root().join(file["vendorPath"].as_str().expect("vendorPath"));
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            assert_eq!(
                hex(&Sha256::digest(&bytes)),
                file["sha256"],
                "{} does not match the lock",
                path.display()
            );
            if file["role"] == "volume" {
                found.push((path, file["expected"].clone()));
            }
        }
    }
    assert_eq!(found.len(), 13, "the lock lists 13 volume files");
    found
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn numbers(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|n| n.as_f64().expect("number"))
        .collect()
}

/// Returns the numbers of a list of rows, row by row.
fn row_numbers(value: &Value) -> Vec<f64> {
    let rows = value.as_array().expect("rows");
    rows.iter().flat_map(numbers).collect()
}

fn assert_close(actual: &[f64], expected: &[f64], what: &str, path: &Path) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{what} length in {}",
        path.display()
    );
    for (a, e) in actual.iter().zip(expected) {
        assert!(
            (a - e).abs() <= 1e-4 * e.abs().max(1.0),
            "{what} in {}: {actual:?} != {expected:?}",
            path.display()
        );
    }
}

fn read(path: &Path) -> Volume {
    volume::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// Writes a file, then reads it.
fn read_contents(name: &str, contents: &[u8]) -> volume::VolumeResult<Volume> {
    let path = tempfile::tempdir()
        .expect("temporary folder")
        .keep()
        .join(name);
    std::fs::write(&path, contents).expect("volume");
    volume::read(&path)
}

/// Returns the text of a field in the header report.
fn field<'a>(volume: &'a Volume, name: &str) -> &'a str {
    let mut fields = volume.header.fields.iter();
    let found = fields.find(|(listed, _)| listed == name);
    &found.unwrap_or_else(|| panic!("no {name} field")).1
}

#[test]
fn format_readers_match_automatic_detection() {
    for (path, expected) in volume_files() {
        let direct = match expected["format"].as_str().unwrap() {
            "nifti-1" | "nifti-2" => neuroimg::nifti::read(&path),
            "mgh" => neuroimg::mgh::read(&path),
            "nrrd" => neuroimg::nrrd::read(&path),
            "metaimage" => neuroimg::metaimage::read(&path),
            other => panic!("Unexpected volume format {other}"),
        }
        .unwrap();
        let automatic = neuroimg::read(&path).unwrap();
        assert_eq!(direct.data, automatic.data, "{}", path.display());
        assert_eq!(
            serde_json::to_value(&direct).unwrap(),
            serde_json::to_value(&automatic).unwrap(),
            "{}",
            path.display()
        );
    }
}

#[test]
fn direct_readers_reject_short_or_unrelated_headers() {
    let folder = tempfile::tempdir().unwrap().keep();
    for (name, bytes) in [
        ("empty", &b""[..]),
        ("short", b"NR"),
        ("unrelated", b"text"),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        assert!(neuroimg::nifti::read(&path).is_err());
        assert!(neuroimg::nrrd::read(&path).is_err());
        assert!(neuroimg::mgh::read(&path).is_err());
        assert!(neuroimg::metaimage::read(&path).is_err());
    }
}

#[test]
fn every_volume_file_matches_its_independent_reader() {
    for (path, expected) in volume_files() {
        let volume = read(&path);
        let shown = path.display();
        assert_eq!(
            volume.format.name(),
            expected["format"],
            "format of {shown}"
        );
        assert_eq!(
            serde_json::json!(volume.dims),
            expected["dims"],
            "dims of {shown}"
        );
        assert_eq!(
            volume.voxel_type.name(),
            expected["elementType"],
            "element type of {shown}"
        );

        let values = volume
            .values()
            .unwrap_or_else(|error| panic!("values of {shown}: {error}"));
        assert_eq!(
            values.len() as u64,
            expected["voxelCount"].as_u64().expect("count"),
            "voxel count of {shown}"
        );
        let bytes: Vec<u8> = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        assert_eq!(
            hex(&Sha256::digest(&bytes)),
            expected["voxelSha256"],
            "voxel values of {shown}"
        );

        if let Some(spacing) = expected.get("spacing") {
            let mut spacing = numbers(spacing);
            // NiBabel keeps the milliseconds of the repetition time in this format.
            if volume.format == Format::Mgh
                && let Some(repetition_time) = spacing.get_mut(3)
            {
                *repetition_time /= 1000.0;
            }
            assert_close(&volume.spacing, &spacing, "spacing", &path);
        }
        if let Some(slope) = expected.get("sclSlope") {
            let scale = volume.scale.map(|scale| scale.slope);
            assert_eq!(scale, slope.as_f64(), "slope of {shown}");
        }
    }
}

#[test]
fn nifti_text_fields_are_read_whole_including_text_after_a_nul() {
    for (path, expected) in volume_files() {
        let Some(text) = expected.get("textHex").and_then(Value::as_object) else {
            continue;
        };
        let volume = read(&path);
        for (name, hex_value) in text {
            let field = volume
                .header
                .text
                .iter()
                .find(|field| &field.name == name)
                .unwrap_or_else(|| panic!("{} has no {name} field", path.display()));
            assert_eq!(
                &Value::String(hex(&field.raw)),
                hex_value,
                "{name} of {}",
                path.display()
            );
        }
        let codes: Vec<i64> = volume
            .header
            .extensions
            .iter()
            .map(|extension| i64::from(extension.ecode))
            .collect();
        let expected_codes: Vec<i64> = expected["extensionCodes"]
            .as_array()
            .expect("codes")
            .iter()
            .map(|code| code.as_i64().expect("code"))
            .collect();
        assert_eq!(
            codes,
            expected_codes,
            "extension codes of {}",
            path.display()
        );
    }
    let example = data_root().join("vendor/volume/nibabel/example4d.nii.gz");
    let descrip = read(&example)
        .header
        .text
        .into_iter()
        .find(|field| field.name == "descrip")
        .expect("descrip");
    assert!(
        descrip.hidden_after_nul,
        "the text after the NUL in descrip is flagged"
    );
    assert_eq!(
        descrip.value,
        "FSL3.3\\x00 v2.25 NIfTI-1 Single file format"
    );
}

#[test]
fn affine_matrices_and_orientation_codes_match_nibabel() {
    for (path, expected) in volume_files() {
        let Some(affine) = expected.get("affine") else {
            continue;
        };
        let volume = read(&path);
        let actual = volume.geometry.affine.expect("affine matrix");
        assert_close(&actual.concat(), &row_numbers(affine), "affine", &path);
        for (key, name) in [("sformCode", "sform_code"), ("qformCode", "qform_code")] {
            if let Some(code) = expected.get(key) {
                let listed = field(&volume, name);
                assert!(
                    listed.starts_with(&format!("{code} ")),
                    "{name} of {}: {listed}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn metaimage_geometry_matches_simpleitk() {
    for (path, expected) in volume_files() {
        let Some(origin) = expected.get("origin") else {
            continue;
        };
        let volume = read(&path);
        assert_close(&volume.geometry.origin, &numbers(origin), "origin", &path);
        let direction: Vec<f64> = (0..volume.dims.len())
            .flat_map(|row| {
                volume
                    .geometry
                    .direction
                    .iter()
                    .map(move |column| column[row])
            })
            .collect();
        assert_close(
            &direction,
            &numbers(&expected["direction"]),
            "direction",
            &path,
        );
    }
}

#[test]
fn nrrd_headers_match_pynrrd() {
    for (path, expected) in volume_files() {
        if expected["format"] != "nrrd" {
            continue;
        }
        let volume = read(&path);
        let fields = &expected["fields"];
        for (name, value) in fields.as_object().expect("fields") {
            let listed = field(&volume, name);
            if let Some(text) = value.as_str() {
                // The report keeps the space after the `:=` of a key/value pair. pynrrd drops it.
                assert_eq!(listed.trim(), text, "{name} of {}", path.display());
            }
        }
        if let Some(spacings) = fields.get("spacings") {
            assert_close(&volume.spacing, &numbers(spacings), "spacing", &path);
        }
        if let Some(directions) = fields.get("space directions") {
            let geometry = &volume.geometry;
            assert_eq!(geometry.space, fields["space"], "{}", path.display());
            let origin = numbers(&fields["space origin"]);
            assert_close(&geometry.origin, &origin, "origin", &path);
            // A direction times its spacing is the stored vector.
            let vectors: Vec<f64> = geometry
                .direction
                .iter()
                .zip(&volume.spacing)
                .flat_map(|(direction, spacing)| direction.iter().map(move |value| value * spacing))
                .collect();
            assert_close(&vectors, &row_numbers(directions), "directions", &path);
        }
    }
}

#[test]
fn nifti_extension_text_is_listed_even_with_a_malformed_size() {
    let path = data_root().join("vendor/volume/nibabel/example4d.nii.gz");
    let volume = read(&path);
    assert!(
        volume
            .header
            .extensions
            .iter()
            .all(|extension| extension.ecode_name == "comment")
    );
    let listed: usize = volume
        .header
        .extensions
        .iter()
        .map(|extension| extension.strings.len())
        .sum();
    assert!(listed > 0, "the comment extensions have no listed text");
    assert!(
        volume
            .header
            .strings
            .iter()
            .any(|found| found.offset == 360 && found.text.contains("extcomment1"))
    );

    // The text after an extension with a malformed size is also listed.
    let compressed = std::fs::read(&path).expect("example volume");
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut flate2::read::GzDecoder::new(&compressed[..]),
        &mut bytes,
    )
    .expect("gzip data");
    bytes[352..356].copy_from_slice(&7i32.to_le_bytes());
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    let path = folder.join("malformed.nii");
    std::fs::write(&path, bytes).expect("volume");
    let volume = read(&path);
    assert!(volume.header.extensions.is_empty());
    let mut strings = volume.header.strings.iter();
    assert!(strings.any(|found| found.text.contains("extcomment1")));
}

/// Checks that a read failed with [`volume::VolumeError::Malformed`] and returns the error text.
fn assert_malformed_result(result: volume::VolumeResult<Volume>, what: &str) -> String {
    match result {
        Err(volume::VolumeError::Malformed(text)) => text,
        result => panic!("{what}: {result:?}"),
    }
}

/// Writes a malformed file, checks that it is rejected and returns the error text.
fn assert_malformed(name: &str, contents: impl AsRef<[u8]>) -> String {
    assert_malformed_result(read_contents(name, contents.as_ref()), name)
}

#[test]
fn empty_and_zero_sizes_are_rejected() {
    for (axes, sizes, reason) in [(0, "", "no dimensions"), (2, "0 4", "size of 0")] {
        for (name, header) in [
            (
                "sizes.mha",
                format!(
                    "NDims = {axes}\nDimSize = {sizes}\nElementType = MET_UCHAR\n\
                     ElementDataFile = LOCAL\nabcd"
                ),
            ),
            (
                "sizes.nrrd",
                format!(
                    "NRRD0004\ntype: uint8\ndimension: {axes}\nsizes: {sizes}\nencoding: raw\n\n\
                     abcd"
                ),
            ),
        ] {
            let text = assert_malformed(name, header);
            assert!(text.contains(reason), "{name}: {text}");
        }
    }
}

#[test]
fn nrrd_and_metaimage_volumes_have_at_most_16_axes() {
    for axes in [16, 17] {
        let sizes = vec!["1"; axes].join(" ");
        for (name, header) in [
            (
                "axes.mha",
                format!(
                    "NDims = {axes}\nDimSize = {sizes}\nElementType = MET_UCHAR\n\
                     ElementDataFile = LOCAL\na"
                ),
            ),
            (
                "axes.nrrd",
                format!(
                    "NRRD0004\ntype: uint8\ndimension: {axes}\nsizes: {sizes}\nencoding: raw\n\na"
                ),
            ),
        ] {
            if axes == 16 {
                let volume = read_contents(name, header.as_bytes()).expect(name);
                assert_eq!(volume.dims, [1; 16], "{name}");
            } else {
                let text = assert_malformed(name, header);
                assert!(text.contains("at most 16"), "{name}: {text}");
            }
        }
    }
}

#[test]
fn ascii_sizes_beyond_the_text_are_rejected() {
    let text = assert_malformed(
        "large.nrrd",
        "NRRD0004\ntype: double\ndimension: 1\nsizes: 2000000000000000000\nencoding: ascii\n\n\
         1 2 3\n",
    );
    assert!(text.contains("ASCII voxel data stops"), "{text}");
}

#[test]
fn data_file_patterns_with_excessive_widths_are_rejected() {
    let text = assert_malformed(
        "wide.nhdr",
        "NRRD0004\ntype: uint8\ndimension: 1\nsizes: 4\nencoding: raw\n\
         data file: s%070000d.raw 1 2 1\n\n",
    );
    assert!(text.contains("s%070000d.raw"), "{text}");
}

#[test]
fn text_voxels_cannot_be_located_from_the_end_of_the_file() {
    // The number of voxels does not give the length of their text.
    for encoding in ["txt", "text", "ascii", "hex"] {
        let header = format!(
            "NRRD0004\ntype: int\ndimension: 1\nsizes: 2\nendian: little\nencoding: {encoding}\n\
             byte skip: -1\n\n1234 4567\n"
        );
        let text = assert_malformed("text.nrrd", header);
        assert!(text.contains("byte skip -1"), "{encoding}: {text}");
    }
    let text = assert_malformed(
        "text.mha",
        "NDims = 1\nDimSize = 2\nBinaryData = False\nHeaderSize = -1\nElementType = MET_INT\n\
         ElementDataFile = LOCAL\n1234 4567\n",
    );
    assert!(text.contains("HeaderSize -1"), "{text}");
}

#[test]
fn data_files_with_their_own_headers_are_read_from_the_end() {
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    std::fs::write(folder.join("s1.raw"), b"head\x01\x02").expect("first slice");
    std::fs::write(folder.join("s2.raw"), b"longer head\x03\x04").expect("second slice");
    let meta = "ObjectType = Image\nNDims = 3\nDimSize = 2 1 2\nElementType = MET_UCHAR\n\
                HeaderSize = -1\nElementDataFile = ";
    let nrrd = "NRRD0004\ntype: uint8\ndimension: 3\nsizes: 2 1 2\nencoding: raw\n\
                byte skip: -1\ndata file: ";
    for (name, contents) in [
        ("list.mhd", format!("{meta}LIST\ns1.raw\ns2.raw\n")),
        ("pattern.mhd", format!("{meta}s%d.raw 1 2 1\n")),
        ("list.nhdr", format!("{nrrd}LIST\ns1.raw\ns2.raw\n")),
        ("pattern.nhdr", format!("{nrrd}s%d.raw 1 2 1\n")),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, contents).expect("header");
        assert_eq!(read(&path).data, [1, 2, 3, 4], "{name}");
    }
    // The Insight Toolkit (ITK) reads a compressed file from its start. It uses only the files that
    // the axes call for.
    let compress = |name: &str, bytes: &[u8]| {
        let file = std::fs::File::create(folder.join(name)).expect("compressed slice");
        let mut encoder = flate2::write::ZlibEncoder::new(file, flate2::Compression::default());
        encoder.write_all(bytes).expect("compressed data");
        encoder.finish().expect("compressed slice");
    };
    compress("z1.zraw", &[1, 2]);
    compress("z2.zraw", &[3, 4]);
    let compressed = meta.replace("HeaderSize", "CompressedData = True\nHeaderSize");
    for (name, contents) in [
        ("zlib.mhd", format!("{compressed}LIST\nz1.zraw\nz2.zraw\n")),
        (
            "surplus.mhd",
            format!("{meta}LIST\ns1.raw\ns2.raw\ns1.raw\n"),
        ),
        (
            "lines.mhd",
            format!(
                "{}LIST 1\ns1.raw\ns2.raw\ns1.raw\n",
                meta.replace("2 1 2", "2 2 1")
            ),
        ),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, contents).expect("header");
        assert_eq!(read(&path).data, [1, 2, 3, 4], "{name}");
    }
    // Each file can also hold one row, or in NRRD several slices.
    for (name, contents) in [
        (
            "rows.nhdr",
            nrrd.replace("2 1 2", "2 2 1") + "LIST 1\ns1.raw\ns2.raw\n",
        ),
        (
            "slab.nhdr",
            nrrd.replace("2 1 2", "1 1 4") + "LIST 3\ns1.raw\ns2.raw\n",
        ),
        (
            "rows_pattern.nhdr",
            nrrd.replace("2 1 2", "2 2 1") + "s%d.raw 1 2 1 1\n",
        ),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, contents).expect("header");
        assert_eq!(read(&path).data, [1, 2, 3, 4], "{name}");
    }
    // A list with missing slices must not fill the gap with header bytes.
    for slices in ["2 1 3", "2 1 4"] {
        for (name, header) in [("short.mhd", meta), ("short.nhdr", nrrd)] {
            for files in ["LIST\ns1.raw\ns2.raw\n", "s%d.raw 1 2 1\n"] {
                let path = folder.join(name);
                let contents = header.replace("2 1 2", slices) + files;
                std::fs::write(&path, contents).expect("header");
                let result = volume::read(&path);
                assert!(
                    matches!(result, Err(volume::VolumeError::Malformed(_))),
                    "{name} {slices}: {result:?}"
                );
            }
        }
    }
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, bytes).expect("compressed data");
    encoder.finish().expect("compressed data")
}

#[test]
fn bytes_after_the_voxels_of_each_data_file_are_ignored() {
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(folder.join(name), bytes).expect("data file");
    };
    let zlib = |bytes: &[u8]| {
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(bytes).expect("compressed data");
        encoder.finish().expect("compressed data")
    };
    write("s1.raw", &[1, 2, 90, 91, 92]);
    write("s2.raw", &[3, 4, 93]);
    write("h1.raw", &[80, 1, 2, 90]);
    write("h2.raw", &[81, 3, 4, 91]);
    write("s1.gz", &gzip(&[1, 2, 90]));
    write("s2.gz", &gzip(&[3, 4, 91]));
    write("s1.zraw", &zlib(&[1, 2, 90]));
    write("s2.zraw", &zlib(&[3, 4, 91]));
    write("s1.txt", b"1 2 90");
    write("s2.txt", b"3 4 91");
    write("t1.txt", b"1 2");
    write("t2.txt", b"3 4");
    write("s1.hex", b"01 02 5a");
    write("s2.hex", b"03 04 5b");
    write("c1.hex", b"01 2");
    write("j1.hex", b"01 02\nend");
    write("j2.hex", b"03 04 5");
    write("j1.txt", b"1 2 \xff\xfe");
    write("j2.txt", b"3 4\n");
    for value in 1..5 {
        write(&format!("v{value}.raw"), &[value, 99]);
    }
    write("whole.raw", &[1, 2, 3, 4, 90]);
    let meta = |fields: &str, source: &str| {
        format!(
            "ObjectType = Image\nNDims = 3\nDimSize = 2 1 2\nElementType = MET_UCHAR\n\
             {fields}ElementDataFile = {source}\n"
        )
    };
    let nrrd = |encoding: &str, fields: &str, source: &str| {
        format!(
            "NRRD0004\ntype: uint8\ndimension: 3\nsizes: 2 1 2\nencoding: {encoding}\n\
             {fields}data file: {source}\n"
        )
    };
    let raw = "LIST\ns1.raw\ns2.raw";
    let skip = "LIST\nh1.raw\nh2.raw";
    let text = "LIST\ns1.txt\ns2.txt";
    let joined = "LIST\nt1.txt\nt2.txt";
    for (name, contents) in [
        ("list.mhd", meta("", raw)),
        ("pattern.mhd", meta("", "s%d.raw 1 2 1")),
        ("surplus.mhd", meta("", "LIST\ns1.raw\ns2.raw\ns1.raw")),
        ("skip.mhd", meta("HeaderSize = 1\n", skip)),
        (
            "zlib.mhd",
            meta("CompressedData = True\n", "LIST\ns1.zraw\ns2.zraw"),
        ),
        ("text.mhd", meta("BinaryData = False\n", text)),
        ("joined.mhd", meta("BinaryData = False\n", joined)),
        // The MetaImage documentation writes the number of axes as `2D`.
        (
            "axes.mhd",
            meta("", &raw.replace("LIST", "LIST 2D"))
                .replace("2 1 2", "2 1 2 1")
                .replace("NDims = 3", "NDims = 4"),
        ),
        ("full.mhd", meta("", "LIST 3\nwhole.raw\ns1.raw")),
        ("list.nhdr", nrrd("raw", "", raw)),
        ("pattern.nhdr", nrrd("raw", "", "s%d.raw 1 2 1")),
        ("skip.nhdr", nrrd("raw", "byte skip: 1\n", skip)),
        ("gzip.nhdr", nrrd("gzip", "", "LIST\ns1.gz\ns2.gz")),
        ("text.nhdr", nrrd("text", "", text)),
        ("joined.nhdr", nrrd("text", "", joined)),
        ("hex.nhdr", nrrd("hex", "", "LIST\ns1.hex\ns2.hex")),
        ("slab.nhdr", nrrd("raw", "", "LIST 3\ns1.raw\ns2.raw")),
        (
            "rows.nhdr",
            nrrd("raw", "", "LIST 1\ns1.raw\ns2.raw").replace("2 1 2", "2 2 1"),
        ),
        (
            "axes.nhdr",
            nrrd("raw", "", &raw.replace("LIST", "LIST 2D"))
                .replace("2 1 2", "2 1 2 1")
                .replace("dimension: 3", "dimension: 4"),
        ),
        ("junk.nhdr", nrrd("hex", "", "LIST\nj1.hex\nj2.hex")),
        ("words.nhdr", nrrd("text", "", "LIST\nj1.txt\nj2.txt")),
        (
            "line.nhdr",
            nrrd("raw", "", "LIST\nv1.raw\nv2.raw\nv3.raw\nv4.raw")
                .replace("dimension: 3", "dimension: 1")
                .replace("2 1 2", "4"),
        ),
    ] {
        write(name, contents.as_bytes());
        assert_eq!(read(&folder.join(name)).data, [1, 2, 3, 4], "{name}");
    }
    // Bytes after the compressed data are not part of it, but a second stream is.
    let bzip2 = |bytes: &[u8]| {
        let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
        encoder.write_all(bytes).expect("compressed data");
        encoder.finish().expect("compressed data")
    };
    for (encoding, first, second) in [
        ("gzip", gzip(&[1]), gzip(&[2])),
        ("bzip2", bzip2(&[1]), bzip2(&[2])),
    ] {
        let last = if encoding == "gzip" {
            gzip(&[3, 4])
        } else {
            bzip2(&[3, 4])
        };
        for padding in [&[0; 20][..], b"junk"] {
            write("m1.bin", &[&first[..], &second, padding].concat());
            write("m2.bin", &[&last[..], padding].concat());
            write(
                "padded.nhdr",
                nrrd(encoding, "", "LIST\nm1.bin\nm2.bin").as_bytes(),
            );
            let data = read(&folder.join("padded.nhdr")).data;
            assert_eq!(data, [1, 2, 3, 4], "{encoding} {padding:?}");
            write("m2.bin", &last[..last.len() - 1]);
            let result = volume::read(folder.join("padded.nhdr"));
            assert!(
                matches!(result, Err(volume::VolumeError::Malformed(_))),
                "{result:?}"
            );
        }
    }
    // A stream with a damaged or cut start must not pass for extra bytes.
    for (encoding, first, second) in [
        ("gzip", gzip(&[80, 1, 2, 3]), gzip(&[4])),
        ("bzip2", bzip2(&[80, 1, 2, 3]), bzip2(&[4])),
    ] {
        let header = nrrd(encoding, "byte skip: -1\n", "m1.bin");
        write("damaged.nhdr", header.as_bytes());
        write("m1.bin", &[&first[..], &second].concat());
        assert_eq!(read(&folder.join("damaged.nhdr")).data, [1, 2, 3, 4]);
        let mut damaged = second.clone();
        damaged[1] ^= 4;
        for rest in [&damaged[..], &second[..1], &second[..2]] {
            write("m1.bin", &[&first[..], rest].concat());
            let result = volume::read(folder.join("damaged.nhdr"));
            assert!(
                matches!(result, Err(volume::VolumeError::Malformed(_))),
                "{encoding} {rest:?}: {result:?}"
            );
        }
    }
    // Extra bytes must not fill a missing slice or the end of a short file.
    write("short.raw", &[1]);
    write("long.raw", &[2, 3, 4]);
    let short = "LIST\nshort.raw\nlong.raw";
    for (name, contents) in [
        ("missing.mhd", meta("", raw).replace("2 1 2", "2 1 3")),
        (
            "missing.nhdr",
            nrrd("raw", "", raw).replace("2 1 2", "2 1 3"),
        ),
        ("one.mhd", meta("", "LIST\nwhole.raw")),
        ("one.nhdr", nrrd("raw", "", "LIST\nwhole.raw")),
        (
            "full.mhd",
            meta("", "LIST 3\ns1.raw\ns2.raw").replace("2 1 2", "2 1 3"),
        ),
        (
            "uneven.nhdr",
            nrrd("raw", "", "LIST 3\ns1.raw\ns2.raw").replace("2 1 2", "2 1 3"),
        ),
        ("cut.nhdr", nrrd("hex", "", "LIST\nc1.hex\ns2.hex")),
        ("short.mhd", meta("", short)),
        ("short.nhdr", nrrd("raw", "", short)),
    ] {
        write(name, contents.as_bytes());
        let result = volume::read(folder.join(name));
        assert!(
            matches!(result, Err(volume::VolumeError::Malformed(_))),
            "{name}: {result:?}"
        );
    }
}

#[test]
fn numbered_metaimage_names_can_hold_spaces_and_omit_numbers() {
    // The expected slices are what SimpleITK 2.5.8 reads, unless a comment says otherwise.
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    let write = |name: &str, bytes: &[u8]| {
        std::fs::write(folder.join(name), bytes).expect("data file");
    };
    for number in 0..12u8 {
        for name in [
            format!("p{number}.raw"),
            format!("p{number:03}.raw"),
            format!("a b{number}.raw"),
            format!("x{number} y z.raw"),
            format!("q{number}.raw 7"),
        ] {
            write(&name, &[number, number]);
        }
    }
    write("50%dose.raw", &[7, 7, 8, 8, 9, 9]);
    let read_source = |source: &str| {
        let header = format!(
            "ObjectType = Image\nNDims = 3\nDimSize = 2 1 3\nElementType = MET_UCHAR\n\
             ElementDataFile = {source}\n"
        );
        write("names.mhd", header.as_bytes());
        volume::read(folder.join("names.mhd"))
    };
    for (source, slices) in [
        ("p%d.raw", [1, 2, 3]),
        ("p%03d.raw", [1, 2, 3]),
        ("p%d.raw 2", [2, 3, 4]),
        ("p%d.raw 0", [0, 1, 2]),
        ("p%d.raw 2 6", [2, 3, 4]),
        ("p%d.raw 2 8", [2, 4, 6]),
        ("p%d.raw 2 6 2", [2, 4, 6]),
        ("p%d.raw 2 90 1", [2, 3, 4]),
        ("a b%d.raw 2 4 1", [2, 3, 4]),
        ("a  b%d.raw 2 4 1", [2, 3, 4]),
        ("x%d y z.raw 2 4 1", [2, 3, 4]),
        ("q%d.raw 7 2 4 1", [2, 3, 4]),
        // SimpleITK 2.5.8 does not return these slices.
        ("p%d.raw 2 4", [2, 3, 4]),
        ("p%d.raw 6 2 -2", [6, 4, 2]),
        ("a b%d.raw", [1, 2, 3]),
        ("x%d y z.raw 2", [2, 3, 4]),
        ("50%dose.raw", [7, 8, 9]),
    ] {
        let result = read_source(source);
        let data = result
            .unwrap_or_else(|error| panic!("{source}: {error}"))
            .data;
        assert_eq!(data, slices.map(|slice| [slice; 2]).concat(), "{source}");
    }
    for source in [
        "p%d.raw 2 3 1",
        "p%d.raw 2 4 0",
        "p%d.raw 10",
        "p%d.raw 2 x 1",
        "r%d.raw",
        "50%.raw",
    ] {
        let result = read_source(source);
        assert!(result.is_err(), "{source}: {result:?}");
    }
    // The error for a missing plain file with a percent sign states its own name.
    let error = read_source("60%.raw").expect_err("missing file");
    assert!(matches!(error, volume::VolumeError::Io { .. }), "{error:?}");
    assert!(error.to_string().contains("60%.raw"), "{error}");
    let error = read_source("../50%dose.raw").expect_err("outside file");
    assert!(error.to_string().contains("../50%dose.raw"), "{error}");
}

#[test]
fn metaimage_data_after_the_header_has_three_spellings() {
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    let path = folder.join("local.mha");
    for spelling in ["LOCAL", "Local", "local"] {
        let header = format!(
            "ObjectType = Image\nNDims = 3\nDimSize = 2 1 2\nElementType = MET_UCHAR\n\
             ElementDataFile = {spelling}\n"
        );
        std::fs::write(&path, [header.as_bytes(), &[1, 2, 3, 4]].concat()).expect("volume");
        assert_eq!(read(&path).data, [1, 2, 3, 4], "{spelling}");
    }
}

#[derive(Clone, Copy)]
enum ByteOrder {
    Little,
    Big,
}

/// Writes a 2 x 3 x 4 volume of the 16-bit integers 1 to 24 after the header text, then reads it.
fn read_numbered(name: &str, header: &str, byte_order: ByteOrder) -> volume::VolumeResult<Volume> {
    let voxels = (1..=24i16).flat_map(|value| match byte_order {
        ByteOrder::Little => value.to_le_bytes(),
        ByteOrder::Big => value.to_be_bytes(),
    });
    let bytes: Vec<u8> = header.bytes().chain(voxels).collect();
    read_contents(name, &bytes)
}

fn read_numbered_nrrd(fields: &str, byte_order: ByteOrder) -> volume::VolumeResult<Volume> {
    let header =
        format!("NRRD0004\ntype: short\ndimension: 3\nsizes: 2 3 4\nencoding: raw\n{fields}\n\n");
    read_numbered("numbers.nrrd", &header, byte_order)
}

fn stored_numbers() -> Vec<f64> {
    (1..=24).map(f64::from).collect()
}

#[test]
fn nrrd_byte_order_ignores_case_and_is_never_guessed() {
    for (value, byte_order) in [
        ("big", ByteOrder::Big),
        ("Big", ByteOrder::Big),
        ("BIG", ByteOrder::Big),
        ("little", ByteOrder::Little),
        ("LITTLE", ByteOrder::Little),
    ] {
        let volume = read_numbered_nrrd(&format!("endian: {value}"), byte_order).expect(value);
        assert_eq!(
            volume.values().expect("values"),
            stored_numbers(),
            "{value}"
        );
    }
    for fields in ["# no byte order", "endian: middle"] {
        let result = read_numbered_nrrd(fields, ByteOrder::Big);
        assert!(
            matches!(result, Err(volume::VolumeError::Malformed(_))),
            "{fields}: {result:?}"
        );
    }
    // Text and single bytes have no byte order.
    for (element, encoding, data) in [("short", "ascii", "1 2\n"), ("uchar", "raw", "ab")] {
        let header = format!(
            "NRRD0004\ntype: {element}\ndimension: 1\nsizes: 2\nencoding: {encoding}\n\n{data}"
        );
        read_numbered("no-order.nrrd", &header, ByteOrder::Little).expect(encoding);
    }
}

#[test]
fn metaimage_flags_accept_short_forms() {
    let read_flag = |flag: &str, byte_order: ByteOrder| {
        let header = format!(
            "ObjectType = Image\nNDims = 3\nDimSize = 2 3 4\n{flag}\nElementType = MET_SHORT\n\
             ElementDataFile = LOCAL\n"
        );
        read_numbered("flag.mha", &header, byte_order)
    };
    for field in ["ElementByteOrderMSB", "BinaryDataByteOrderMSB"] {
        for (value, byte_order) in [
            ("True", ByteOrder::Big),
            ("TRUE", ByteOrder::Big),
            ("T", ByteOrder::Big),
            ("t", ByteOrder::Big),
            ("1", ByteOrder::Big),
            ("False", ByteOrder::Little),
            ("F", ByteOrder::Little),
            ("0", ByteOrder::Little),
        ] {
            let flag = format!("{field} = {value}");
            let volume = read_flag(&flag, byte_order).expect(&flag);
            assert_eq!(volume.values().expect("values"), stored_numbers(), "{flag}");
        }
    }
    // ITK follows BinaryDataByteOrderMSB when the two fields disagree.
    for (binary, element, byte_order) in [
        ("true", "false", ByteOrder::Big),
        ("false", "true", ByteOrder::Little),
    ] {
        let flags = format!("BinaryDataByteOrderMSB = {binary}\nElementByteOrderMSB = {element}");
        let volume = read_flag(&flags, byte_order).expect(&flags);
        assert_eq!(
            volume.values().expect("values"),
            stored_numbers(),
            "{flags}"
        );
    }
    for flag in ["ElementByteOrderMSB = yes", "CompressedData = maybe"] {
        let result = read_flag(flag, ByteOrder::Little);
        assert!(
            matches!(result, Err(volume::VolumeError::Malformed(_))),
            "{flag}: {result:?}"
        );
    }

    let folder = tempfile::tempdir().expect("temporary folder").keep();
    let path = folder.join("data.mha");
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, &[7, 8]).expect("compressed voxels");
    let compressed = encoder.finish().expect("compressed voxels");
    for (flag, data) in [
        ("CompressedData = T", &compressed[..]),
        ("CompressedData = 1", &compressed),
        ("BinaryData = F", b"7 8"),
        ("BinaryData = 0", b"7 8"),
    ] {
        let header = format!(
            "NDims = 1\nDimSize = 2\n{flag}\nElementType = MET_UCHAR\nElementDataFile = LOCAL\n"
        );
        std::fs::write(&path, [header.as_bytes(), data].concat()).expect("volume");
        assert_eq!(read(&path).data, [7, 8], "{flag}");
    }
}

#[test]
fn nrrd_positions_are_read_from_every_field_that_states_them() {
    // These origins come from SimpleITK 2.5.8. It ignores the spacing that the axis limits imply.
    let spacings = "spacings: 2 2 3\naxis mins: -10 -20 -30";
    for (fields, spacing, origin) in [
        (
            "space: LPS\nspacedirections: (2,0,0) (0,3,0) (0,0,4)\nspaceorigin: (5,6,7)",
            [2., 3., 4.],
            [5., 6., 7.],
        ),
        (spacings, [2., 2., 3.], [-9., -19., -28.5]),
        (
            "spacings: 2 2 3\naxismins: -10 -20 -30",
            [2., 2., 3.],
            [-9., -19., -28.5],
        ),
        (
            &format!("{spacings}\ncenters: Node cell ???"),
            [2., 2., 3.],
            [-10., -19., -28.5],
        ),
        (
            &format!("{spacings}\ncenterings: node node node"),
            [2., 2., 3.],
            [-10., -20., -30.],
        ),
        (
            "axis mins: 0 0 0\naxis maxs: 4 6 12",
            [2., 2., 3.],
            [1., 1., 1.5],
        ),
        (
            "axis mins: 0 0 0\naxis maxs: 4 6 12\ncenters: node node node",
            [4., 3., 4.],
            [0., 0., 0.],
        ),
        // A `nan` spacing leaves the step to the axis limits.
        (
            "spacings: nan 2 3\naxis mins: 0 0 0\naxis maxs: 4 nan 1.#QNAN",
            [2., 2., 3.],
            [1., 1., 1.5],
        ),
    ] {
        let header_fields = format!("endian: little\n{fields}");
        let volume = read_numbered_nrrd(&header_fields, ByteOrder::Little).expect(fields);
        assert_eq!(volume.spacing, spacing, "{fields}");
        assert_eq!(volume.geometry.origin, origin, "{fields}");
    }
    // Without a step, the center of the first voxel is unknown.
    for limits in ["axis mins: nan nan nan", "axis mins: -10 -20 -30"] {
        let fields = format!("endian: little\n{limits}");
        let volume = read_numbered_nrrd(&fields, ByteOrder::Little).expect(limits);
        assert_eq!(volume.spacing, [1., 1., 1.], "{limits}");
        assert!(volume.geometry.origin.is_empty(), "{limits}");
    }
}

fn read_metaimage(fields: &str) -> volume::VolumeResult<Volume> {
    let header = format!(
        "ObjectType = Image\nNDims = 3\nDimSize = 2 3 4\n{fields}\nElementType = MET_SHORT\n\
         ElementDataFile = LOCAL\n"
    );
    read_numbered("numbers.mha", &header, ByteOrder::Little)
}

fn has_note(volume: &Volume, text: &str) -> bool {
    volume.header.notes.iter().any(|note| note.contains(text))
}

/// Returns the 352 bytes before the voxels in a file with an `n+1` magic.
///
/// The header is version 1 of the Neuroimaging Informatics Technology Initiative (NIfTI) format.
fn nifti_header(dim: [i16; 8], datatype: i16, bitpix: i16, byte_order: ByteOrder) -> Vec<u8> {
    // The offsets are from nifti1.h: `sizeof_hdr`, `dim`, `pixdim`, `datatype`, `bitpix`,
    // `vox_offset` and `magic`.
    let mut bytes = vec![0; 352];
    let mut write = |offset: usize, field: &mut [u8]| {
        if matches!(byte_order, ByteOrder::Big) {
            field.reverse();
        }
        bytes[offset..offset + field.len()].copy_from_slice(field);
    };
    write(0, &mut 348i32.to_le_bytes());
    for (index, value) in dim.into_iter().enumerate() {
        write(40 + index * 2, &mut value.to_le_bytes());
        write(76 + index * 4, &mut 1f32.to_le_bytes());
    }
    write(70, &mut datatype.to_le_bytes());
    write(72, &mut bitpix.to_le_bytes());
    write(108, &mut 352f32.to_le_bytes());
    bytes[344..348].copy_from_slice(b"n+1\0");
    bytes
}

/// Returns 24 little-endian voxels of 16 bits after their NIfTI header.
fn nifti_bytes(dim: [i16; 8]) -> Vec<u8> {
    let mut bytes = nifti_header(dim, 4, 16, ByteOrder::Little);
    bytes.extend((1..=24i16).flat_map(i16::to_le_bytes));
    bytes
}

fn read_nifti_bytes(bytes: &[u8]) -> volume::VolumeResult<Volume> {
    read_contents("volume.nii", bytes)
}

#[test]
fn every_decodable_voxel_type_is_read_in_both_byte_orders() {
    fn stored<T, const N: usize>(values: [T; 2], to_bytes: fn(T) -> [u8; N]) -> Vec<u8> {
        values.into_iter().flat_map(to_bytes).collect()
    }
    // The datatype codes are from nifti1.h. As 64-bit floats, the largest 64-bit integers round up.
    for (datatype, element, voxels, expected) in [
        (
            2,
            VoxelType::U8,
            stored([1, u8::MAX], u8::to_le_bytes),
            [1., 255.],
        ),
        (
            256,
            VoxelType::I8,
            stored([i8::MIN, i8::MAX], i8::to_le_bytes),
            [-128., 127.],
        ),
        (
            512,
            VoxelType::U16,
            stored([1, u16::MAX], u16::to_le_bytes),
            [1., 65_535.],
        ),
        (
            4,
            VoxelType::I16,
            stored([i16::MIN, i16::MAX], i16::to_le_bytes),
            [-32_768., 32_767.],
        ),
        (
            768,
            VoxelType::U32,
            stored([1, u32::MAX], u32::to_le_bytes),
            [1., 4_294_967_295.],
        ),
        (
            8,
            VoxelType::I32,
            stored([i32::MIN, i32::MAX], i32::to_le_bytes),
            [-2_147_483_648., 2_147_483_647.],
        ),
        (
            1280,
            VoxelType::U64,
            stored([1, u64::MAX], u64::to_le_bytes),
            [1., 18_446_744_073_709_551_616.],
        ),
        (
            1024,
            VoxelType::I64,
            stored([i64::MIN, i64::MAX], i64::to_le_bytes),
            [-9_223_372_036_854_775_808., 9_223_372_036_854_775_808.],
        ),
        (
            16,
            VoxelType::F32,
            stored([f32::MIN, f32::MAX], f32::to_le_bytes),
            [-3.4028234663852886e38, 3.4028234663852886e38],
        ),
        (
            64,
            VoxelType::F64,
            stored([f64::MIN, f64::MAX], f64::to_le_bytes),
            [f64::MIN, f64::MAX],
        ),
    ] {
        let name = element.name();
        let size = voxels.len() / 2;
        let bitpix = i16::try_from(size * 8).expect("bitpix");
        let mut reversed = voxels.clone();
        reversed.chunks_exact_mut(size).for_each(<[u8]>::reverse);
        for (byte_order, data) in [(ByteOrder::Little, &voxels), (ByteOrder::Big, &reversed)] {
            let mut bytes = nifti_header([1, 2, 1, 1, 1, 1, 1, 1], datatype, bitpix, byte_order);
            bytes.extend(data);
            let volume = read_nifti_bytes(&bytes).expect(name);
            assert_eq!(volume.voxel_type, element);
            assert_eq!(volume.data, voxels, "{name}");
            assert_eq!(volume.values().expect("values"), expected, "{name}");
        }
    }
}

#[test]
fn voxels_without_a_single_number_are_stored_but_not_decoded() {
    // The datatype codes are from nifti1.h. The numbers after the element are the bytes in one
    // voxel and in one component. Each component has its own byte order.
    for (datatype, element, size, component) in [
        (32, VoxelType::C64, 8u8, 4),
        (128, VoxelType::Rgb24, 3, 1),
        (1536, VoxelType::F128, 16, 16),
        (1792, VoxelType::C128, 16, 8),
        (2048, VoxelType::C256, 32, 16),
        (2304, VoxelType::Rgba32, 4, 1),
    ] {
        let name = element.name();
        let bitpix = i16::from(size) * 8;
        let mut bytes = nifti_header([1; 8], datatype, bitpix, ByteOrder::Big);
        let voxel: Vec<u8> = (1..=size).collect();
        bytes.extend(&voxel);
        let volume = read_nifti_bytes(&bytes).expect(name);
        assert_eq!(volume.voxel_type, element);
        let expected: Vec<u8> = voxel
            .chunks(component)
            .flat_map(|bytes| bytes.iter().rev().copied())
            .collect();
        assert_eq!(volume.data, expected, "{name}");
        let result = volume.values();
        assert!(
            matches!(result, Err(volume::VolumeError::Unsupported(_))),
            "{name}: {result:?}"
        );
    }
}

#[test]
fn nifti_scaling_does_not_apply_to_rgb24_voxels() {
    // nifti1.h makes this exception. The offset of `scl_slope` is 112.
    let scale = Scale {
        slope: 2.0,
        intercept: 0.0,
    };
    for (datatype, bitpix, expected) in [(4, 16, Some(scale)), (128, 24, None)] {
        let mut bytes = nifti_header([1; 8], datatype, bitpix, ByteOrder::Little);
        bytes[112..116].copy_from_slice(&2f32.to_le_bytes());
        bytes.extend([1, 2, 3]);
        let volume = read_nifti_bytes(&bytes).expect("volume");
        assert_eq!(volume.scale, expected, "datatype {datatype}");
    }
}

#[test]
fn nrrd_and_metaimage_type_names_select_the_voxel_type() {
    // SimpleITK 2.5.8 reads these names as the same types. MET_LONG and MET_ULONG have 4 bytes.
    let voxel = [1u8, 2, 3, 4, 5, 6, 7, 0x88];
    for (names, element, size) in [
        (
            "int, signed int, int32, int32_t, MET_INT, MET_LONG",
            VoxelType::I32,
            4,
        ),
        (
            "uint, unsigned int, uint32, uint32_t, MET_UINT, MET_ULONG",
            VoxelType::U32,
            4,
        ),
        (
            "longlong, long long, long long int, signed long long, signed long long int, int64, \
             int64_t, MET_LONG_LONG",
            VoxelType::I64,
            8,
        ),
        (
            "ulonglong, unsigned long long, unsigned long long int, uint64, uint64_t, \
             MET_ULONG_LONG",
            VoxelType::U64,
            8,
        ),
        ("float, MET_FLOAT", VoxelType::F32, 4),
        ("double, MET_DOUBLE", VoxelType::F64, 8),
    ] {
        for name in names.split(", ") {
            let (file, header) = if name.starts_with("MET_") {
                (
                    "type.mha",
                    format!(
                        "NDims = 1\nDimSize = 1\nElementType = {name}\nElementDataFile = LOCAL\n"
                    ),
                )
            } else {
                (
                    "type.nrrd",
                    format!(
                        "NRRD0004\ntype: {name}\ndimension: 1\nsizes: 1\nendian: little\n\
                         encoding: raw\n\n"
                    ),
                )
            };
            let bytes = [header.as_bytes(), &voxel].concat();
            let volume = read_contents(file, &bytes).expect(name);
            assert_eq!(volume.voxel_type, element, "{name}");
            assert_eq!(volume.data, voxel[..size], "{name}");
        }
    }
}

#[test]
fn qform_half_turns_give_exact_rotations() {
    for tilt in -45..45 {
        // Half a turn around an axis that is tilted in the plane of y and z has a = 0.
        // The offsets are from nifti1.h: `qform_code`, `quatern_b`, `quatern_c` and `quatern_d`.
        let (sine, cosine) = f64::from(tilt).to_radians().sin_cos();
        let mut bytes = nifti_bytes([3, 2, 3, 4, 1, 1, 1, 1]);
        bytes[252..254].copy_from_slice(&1i16.to_le_bytes());
        for (offset, value) in [(256, 0.0), (260, cosine as f32), (264, sine as f32)] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let affine = read_nifti_bytes(&bytes)
            .expect("volume")
            .geometry
            .affine
            .expect("qform");
        let expected = [
            [-1.0, 0.0, 0.0],
            [0.0, cosine * cosine - sine * sine, 2.0 * sine * cosine],
            [0.0, 2.0 * sine * cosine, sine * sine - cosine * cosine],
        ];
        for (row, expected) in affine.iter().zip(expected) {
            for (value, expected) in row.iter().zip(expected) {
                assert!((value - expected).abs() < 1e-6, "{tilt}: {affine:?}");
            }
        }
    }
}

#[test]
fn nifti_sizes_below_one_count_as_one_after_the_first_axis() {
    // nifti2_io.c gives these axes the length 1.
    for dim in [[4, 2, 3, 4, 0, 0, 0, 0], [4, 2, 3, 4, -1, 0, 0, 0]] {
        let volume = read_nifti_bytes(&nifti_bytes(dim)).expect("volume");
        assert_eq!(volume.dims, [2, 3, 4, 1]);
        assert_eq!(volume.values().expect("values"), stored_numbers());
        assert!(has_note(&volume, "dim[4]"));
    }
    let result = read_nifti_bytes(&nifti_bytes([3, 0, 3, 4, 1, 1, 1, 1]));
    assert_malformed_result(result, "dim[1] of 0");
}

#[test]
fn nifti_codes_and_unusual_units_are_named() {
    // The offsets are from nifti1.h: `intent_code`, `qform_code` and `xyzt_units`.
    let mut bytes = nifti_bytes([4, 2, 3, 2, 2, 1, 1, 1]);
    bytes[68..70].copy_from_slice(&22i16.to_le_bytes());
    bytes[252..254].copy_from_slice(&5i16.to_le_bytes());
    bytes[123] = 2 | 32;
    let volume = read_nifti_bytes(&bytes).expect("volume");
    assert_eq!(field(&volume, "intent_code"), "22 (p-value)");
    assert_eq!(field(&volume, "qform_code"), "5 (other template)");
    assert!(has_note(&volume, "hertz"));

    // nifti1.h also defines the intent codes 2006 to 2009 and 2016 to 2018.
    for code in (2006..=2009i16).chain(2016..=2018) {
        bytes[68..70].copy_from_slice(&code.to_le_bytes());
        let volume = read_nifti_bytes(&bytes).expect("volume");
        let intent = field(&volume, "intent_code");
        assert!(intent.starts_with(&format!("{code} (")), "{intent}");
        assert!(!intent.contains("unrecognized"), "{intent}");
    }

    // The unit applies to the fourth axis only.
    let mut bytes = nifti_bytes([3, 2, 3, 4, 1, 1, 1, 1]);
    bytes[123] = 2 | 32;
    let volume = read_nifti_bytes(&bytes).expect("volume");
    assert!(!has_note(&volume, "hertz"));

    // nifti1.h defines no time unit with the code 56.
    bytes[123] = 2 | 56;
    let volume = read_nifti_bytes(&bytes).expect("volume");
    let units = field(&volume, "xyzt_units");
    assert!(units.contains("unregistered"), "{units}");
}

#[test]
fn nifti_pairs_are_read_in_either_case_and_compression() {
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    let pair_header = |byte_order: ByteOrder| {
        let mut header = nifti_header([3, 2, 3, 4, 1, 1, 1, 1], 4, 16, byte_order);
        // The offsets are from nifti1.h: `vox_offset` and `magic`.
        header[108..112].fill(0);
        header[344..348].copy_from_slice(b"ni1\0");
        header
    };
    let mut header = pair_header(ByteOrder::Little);
    let image: Vec<u8> = (1..=24i16).flat_map(i16::to_le_bytes).collect();
    let write = |name: &str, bytes: &[u8]| std::fs::write(folder.join(name), bytes).expect("file");
    write("a.hdr", &header);
    write("a.img.gz", &gzip(&image));
    write("b.hdr.gz", &gzip(&header));
    write("b.img", &image);
    write("SCAN.HDR", &header);
    write("SCAN.IMG", &image);
    write("ZIP.HDR.GZ", &gzip(&header));
    write("ZIP.IMG.GZ", &gzip(&image));
    write("MIXED.HDR", &header);
    write("MIXED.img", &image);
    for name in ["a.hdr", "b.hdr.gz", "SCAN.HDR", "ZIP.HDR.GZ", "MIXED.HDR"] {
        let volume = read(&folder.join(name));
        assert_eq!(volume.values().expect("values"), stored_numbers(), "{name}");
    }
    let error = volume::read(folder.join("b.img")).expect_err("image without its header");
    assert!(error.to_string().contains(".hdr"), "{error}");

    // The big-endian bytes of 8075 are 1f 8b, which also start gzip data.
    write("d.hdr", &pair_header(ByteOrder::Big));
    write("d.img", &8075i16.to_be_bytes().repeat(24));
    let volume = read(&folder.join("d.hdr"));
    assert_eq!(volume.values().expect("values"), [8075.; 24]);

    // An Analyze 7.5 header has no magic. Its orientation bytes are not a NIfTI orientation.
    header[344..348].fill(0);
    write("c.hdr", &header);
    write("c.img", &image);
    let result = volume::read(folder.join("c.hdr"));
    assert!(
        matches!(&result, Err(volume::VolumeError::Unsupported(text)) if text.contains("Analyze")),
        "{result:?}"
    );
}

/// Returns the header of a Massachusetts General Hospital (MGH) file without an orientation.
fn mgh_header(size: [i32; 4], voxel_type: i32) -> Vec<u8> {
    let [width, height, depth, frames] = size;
    let mut bytes: Vec<u8> = [1, width, height, depth, frames, voxel_type]
        .into_iter()
        .flat_map(i32::to_be_bytes)
        .collect();
    bytes.resize(284, 0);
    bytes
}

#[test]
fn mgh_unsigned_16_bit_voxels_are_read() {
    let mut bytes = mgh_header([2, 1, 1, 1], 10);
    bytes.extend([65000u16, 7].into_iter().flat_map(u16::to_be_bytes));
    let volume = read_contents("unsigned.mgh", &bytes).expect("volume");
    assert_eq!(volume.values().expect("values"), [65000., 7.]);
}

#[test]
fn mgh_sizes_below_one_are_rejected() {
    let mut files = vec![vec![0; 284]];
    for size in [
        [0, 1, 1, 1],
        [1, 0, 1, 1],
        [1, 1, 0, 1],
        [1, 1, 1, 0],
        [1, 1, 1, -1],
    ] {
        files.push([mgh_header(size, 0), vec![1]].concat());
    }
    for bytes in files {
        let text = assert_malformed("sizes.mgh", &bytes);
        assert!(text.contains("is not positive"), "{text}");
    }
}

#[test]
fn mgh_voxel_sizes_scale_the_columns_of_the_matrix() {
    // The offsets follow from the field order of the format: `goodRASFlag`, then the voxel sizes,
    // the direction of each axis and the center.
    let mut bytes = mgh_header([2, 3, 4, 1], 0);
    bytes[28..30].copy_from_slice(&1i16.to_be_bytes());
    let orientation: Vec<u8> = [
        [1.5f32, 2., 3.],
        [0.6, 0.8, 0.],
        [0., 0., 1.],
        [0.8, -0.6, 0.],
        [10., -20., 30.],
    ]
    .into_iter()
    .flatten()
    .flat_map(f32::to_be_bytes)
    .collect();
    bytes[30..90].copy_from_slice(&orientation);
    bytes.extend(0..24);
    let volume = read_contents("oblique.mgh", &bytes).expect("volume");
    assert_eq!(volume.spacing, [1.5, 2., 3.]);
    // NiBabel 5.5.0 gives this matrix for the same bytes.
    let expected = [
        [0.9, 0., 2.4, 4.3],
        [1.2, 0., -1.8, -17.6],
        [0., 2., 0., 27.],
        [0., 0., 0., 1.],
    ];
    let affine = volume.geometry.affine.expect("affine matrix");
    let path = Path::new("oblique.mgh");
    assert_close(&affine.concat(), &expected.concat(), "affine", path);
}

#[test]
fn nrrd_headers_that_contradict_themselves_are_rejected() {
    // NrrdIO, the reader in ITK, rejects each of these headers.
    let base = "type: uchar\nencoding: raw";
    for (fields, reason) in [
        ("dimension: 3\nsizes: 2 2", "the NRRD dimension is"),
        ("dimension: 1\nsizes: 2 2", "the NRRD dimension is"),
        ("dimension: 2\nsizes: 2 0", "size of 0"),
        ("dimension: 2\nsizes: 2 2\nsizes: 4 1", "repeats"),
        (
            "dimension: 2\nsizes: 2 2\ncenters: cell cell\ncenterings: node node",
            "repeats",
        ),
        ("dimension: 2\nsizes: 2 2\nspacings: 2", "spacings"),
        (
            "dimension: 2\nsizes: 2 2\nspace: LPS\nspace directions: (1,0,0)",
            "space directions",
        ),
        (
            "dimension: 2\nsizes: 2 2\nspace: LPS\nspace directions: (1,0,0) (0,1,0) (0,0,1)",
            "space directions",
        ),
    ] {
        let header = format!("NRRD0004\n{base}\n{fields}\n\nabcdefgh");
        let text = assert_malformed("contradiction.nrrd", header);
        assert!(text.contains(reason), "{fields}: {text}");
    }
    let newer = format!("NRRD0006\n{base}\ndimension: 1\nsizes: 2\n\nab");
    let result = read_numbered("newer.nrrd", &newer, ByteOrder::Little);
    assert!(
        matches!(result, Err(volume::VolumeError::Unsupported(_))),
        "{result:?}"
    );

    let folder = tempfile::tempdir().expect("temporary folder").keep();
    for index in 0..3 {
        std::fs::write(folder.join(format!("s{index}.raw")), [index]).expect("data file");
    }
    for files in ["s%d.raw 0 2 1", "LIST\ns0.raw\ns1.raw\ns2.raw"] {
        for (count, accepted) in [(2, false), (3, true)] {
            let header =
                format!("NRRD0004\n{base}\ndimension: 2\nsizes: 1 {count}\ndata file: {files}\n");
            let path = folder.join("files.nhdr");
            std::fs::write(&path, header).expect("header");
            assert_eq!(volume::read(&path).is_ok(), accepted, "{files} for {count}");
        }
    }
}

#[test]
fn unusual_nrrd_headers_are_read_as_in_nrrdio() {
    let read_fields = |fields: &str| {
        let header_fields = format!("endian: little\n{fields}");
        read_numbered_nrrd(&header_fields, ByteOrder::Little).expect(fields)
    };

    let volume =
        read_fields("space: LPS\nspace origin: none\nspace directions: (2,0,0) (0,3,0) (0,0,4)");
    assert!(volume.geometry.origin.is_empty());

    let volume = read_fields("content: x:=y\nmykey:=a\\nb\\\\c");
    assert_eq!(field(&volume, "content"), "x:=y");
    assert_eq!(field(&volume, "mykey"), "a\nb\\c");

    // An axis without a direction keeps its spacing.
    let header = "NRRD0004\ntype: Short\ndimension: 4\nsizes: 2 3 2 2\nendian: little\nencoding: raw\n\
                  space: LPS\nspace directions: (2,0,0) (0,3,0) (0,0,4) none\n\
                  spacings: nan nan nan 2.5\n\n";
    let volume = read_numbered("series.nrrd", header, ByteOrder::Little).expect("time step");
    assert_eq!(volume.spacing, [2., 3., 4., 2.5]);

    // NrrdIO takes each word that contains `nan` as NaN. Some C libraries print such words.
    let volume = read_fields(
        "space: LPS\nspace directions: (2,0,0) (0,3,0) (0,0,4)\nspacings: -nan(ind) 1.#QNAN nan",
    );
    assert_eq!(volume.spacing, [2., 3., 4.]);

    // The format page says that a line skip has no effect with a byte skip of -1.
    let volume = read_fields("line skip: 5\nbyte skip: -1");
    assert_eq!(volume.dims, [2, 3, 4]);

    // The components of a vector are not a spatial axis.
    let fields = "kinds: vector domain domain\nspacings: nan 3 4\naxis mins: nan 10 20\n\
                  centers: ??? node node";
    let geometry = read_fields(fields).geometry;
    assert_eq!(geometry.direction, [vec![], vec![1., 0.], vec![0., 1.]]);
    assert_eq!(geometry.origin, [10., 20.]);

    let volume = read_fields("space units: \"um\" \"um\" \"um\"");
    assert!(has_note(&volume, "um"));
    let volume = read_fields("space units: \"mm\" \"mm\" \"mm\"");
    assert!(!has_note(&volume, "mm"));
}

#[test]
fn text_outside_utf_8_does_not_stop_the_reader() {
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    let path = folder.join("latin.nrrd");
    let header =
        b"NRRD0004\n# M\xfcller 37\xb0\ntype: uchar\ndimension: 1\nsizes: 2\nencoding: raw\n\nab";
    std::fs::write(&path, header).expect("volume");
    let volume = read(&path);
    assert_eq!(volume.data, b"ab");
    assert_eq!(volume.header.text[0].raw, b"M\xfcller 37\xb0");
}

#[test]
fn data_file_names_can_start_with_a_dot_folder_or_hold_a_percent_sign() {
    let folder = tempfile::tempdir().expect("temporary folder").keep();
    std::fs::write(folder.join("50% of a b.raw"), b"ab").expect("data file");
    for name in ["50% of a b.raw", "./50% of a b.raw"] {
        for (file, header) in [
            (
                "a.nhdr",
                format!(
                    "NRRD0004\ntype: uchar\ndimension: 1\nsizes: 2\nencoding: raw\ndata file: {name}\n"
                ),
            ),
            (
                "a.mhd",
                format!(
                    "NDims = 1\nDimSize = 2\nElementType = MET_UCHAR\nElementDataFile = {name}\n"
                ),
            ),
        ] {
            let path = folder.join(file);
            std::fs::write(&path, header).expect("header");
            assert_eq!(read(&path).data, b"ab", "{file} {name}");
        }
    }
}

#[test]
fn unusual_metaimage_headers_are_read_as_in_itk() {
    let volume = read_metaimage("Comment: a = b\nElementSpacing: 2 3 4").expect("colons");
    assert_eq!(volume.spacing, [2., 3., 4.]);

    // These origins come from SimpleITK 2.5.8. The last repeated field counts.
    for (fields, origin) in [
        ("Offset = 1 1 1\nOffset = 4 4 4", 4.),
        ("Position = 2 2 2\nOffset = 1 1 1", 1.),
        ("Offset = 1 1 1\nPosition = 2 2 2", 1.),
        ("Origin = 3 3 3\nOffset = 1 1 1\nPosition = 2 2 2", 3.),
    ] {
        let volume = read_metaimage(fields).expect(fields);
        assert_eq!(volume.geometry.origin, [origin; 3], "{fields}");
    }
    // The error states the field with a bad number or too few numbers.
    for (field, value) in [
        ("ElementSize", "1 1 x"),
        ("Origin", "1 1 x"),
        ("Position", "1 1 x"),
        ("Rotation", "1 0 0 0 1 0 0 0 x"),
        ("Orientation", "1 0 0 0 1"),
    ] {
        let error = read_metaimage(&format!("{field} = {value}")).expect_err(field);
        assert!(error.to_string().contains(field), "{field}: {error}");
    }
    let volume = read_metaimage("DistanceUnits = um").expect("units");
    assert!(has_note(&volume, "um"));

    let text = assert_malformed(
        "axes.mha",
        "NDims = 2\nDimSize = 2 2 2\nElementType = MET_UCHAR\nElementDataFile = LOCAL\nabcdefgh",
    );
    assert!(text.contains("NDims"), "{text}");

    // HeaderSize counts from the start of the file, also when the voxels follow the header.
    let fields = "HeaderSize = 0123";
    let length = "ObjectType = Image\nNDims = 3\nDimSize = 2 3 4\n\nElementType = MET_SHORT\n\
                  ElementDataFile = LOCAL\n"
        .len()
        + fields.len();
    let volume = read_metaimage(&format!("HeaderSize = {length:04}")).expect("HeaderSize");
    assert_eq!(volume.values().expect("values"), stored_numbers());
    assert_malformed_result(
        read_metaimage("HeaderSize = 0005"),
        "HeaderSize in the header",
    );

    let folder = tempfile::tempdir().expect("temporary folder").keep();
    std::fs::write(folder.join("a.raw.gz"), gzip(b"ab")).expect("data file");
    let path = folder.join("a.mhd");
    let header = "NDims = 1\nDimSize = 2\nCompressedData = True\nElementType = MET_UCHAR\n\
                  ElementDataFile = a.raw.gz\n";
    std::fs::write(&path, header).expect("header");
    assert_eq!(read(&path).data, b"ab");
}

#[test]
fn metaimage_matrix_rows_are_the_directions_of_the_axes() {
    // SimpleITK 2.5.8 gives these directions for each of the headers.
    let (turned, identity) = ("0 1 0 0 0 1 1 0 0", "1 0 0 0 1 0 0 0 1");
    for fields in [
        format!("TransformMatrix = {turned}"),
        format!("Rotation = {turned}"),
        format!("Orientation = {turned}"),
        format!("Orientation = {identity}\nRotation = {identity}\nTransformMatrix = {turned}"),
        format!("Orientation = {identity}\nRotation = {turned}"),
    ] {
        let volume = read_metaimage(&fields).expect(&fields);
        assert_eq!(
            volume.geometry.direction,
            [[0., 1., 0.], [0., 0., 1.], [1., 0., 0.]],
            "{fields}"
        );
    }
}

#[test]
fn metaimage_integers_in_text_can_have_an_exponent() {
    let read_text = |element: &str, text: &str| {
        let contents = format!(
            "NDims = 1\nDimSize = 2\nBinaryData = False\nElementType = {element}\n\
             ElementDataFile = LOCAL\n{text}\n"
        );
        read_contents("text.mha", contents.as_bytes())
    };
    // SimpleITK 2.5.8 also reads this text as 1000000.
    let volume = read_text("MET_INT", "1e+06 5").expect("exponent");
    assert_eq!(volume.values().expect("values"), [1e6, 5.]);
    // This integer has no exact 64-bit float.
    let volume = read_text("MET_LONG_LONG", "9007199254740993 5").expect("large integer");
    assert_eq!(volume.data[..8], 9_007_199_254_740_993i64.to_le_bytes());
    // The last number is one above the largest value of its type.
    for (element, text) in [
        ("MET_INT", "1.5 5"),
        ("MET_INT", "1e+10 5"),
        ("MET_UCHAR", "-1 5"),
        ("MET_ULONG_LONG", "18446744073709551616 5"),
    ] {
        assert_malformed_result(read_text(element, text), text);
    }
}
