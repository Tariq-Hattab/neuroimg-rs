// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Checks external test files against the values that independent readers recorded.
//!
//! `NEUROIMG_TEST_DATA` is the path of a folder with a `manifest.json` file.
//!
//! # Manifest
//!
//! - The top level has `schema_version` 1 and a `sources` list.
//! - Each source has a `files` list and a `license_record`, which a file can override. The record
//!   holds the `path` and `sha256` of the license file.
//! - Each file has `vendorPath`, `bytes`, `sha256` and `role`. All paths are relative to the
//!   folder.
//! - The role is `volume`, `cifti`, `gifti`, `invalid` or `data`. The test checks only the size and
//!   hash of a `data` file.
//! - Every other role needs `expected`. For an `invalid` file it is `{"read_error": true}`.
//! - An `invalid` file also needs a `decoder`: `volume`, `cifti` or `gifti`.
//!
//! # Hashes
//!
//! Each hash is SHA-256 as lowercase hexadecimal text. A `sha256` key covers a whole file. The
//! other hashes cover numbers in little-endian byte order:
//!
//! - `voxelSha256`: the scaled voxels as 64-bit floats, with the first axis fastest
//! - `storedSha256` (optional): unscaled 64-bit integers, with the first axis fastest
//! - `data_sha256`: the matrix as 32-bit floats, row by row
//! - `places_sha256`: one record for each matrix row. The record of a vertex is the byte `S`, the
//!   length of the structure name, the name and the vertex index. The length is an unsigned 32-bit
//!   integer, and the index is an unsigned 64-bit integer. The record of a voxel is the byte `V`
//!   and three signed 64-bit indices.
//! - `vertices_sha256`: the coordinates of each vertex as 64-bit floats
//! - `triangles_sha256`: the vertex indices of each triangle as unsigned 64-bit integers
//!
//! # Role `volume`
//!
//! `expected` needs these keys:
//!
//! - `format` and `elementType`: serialized names, such as `nifti-1` and `int16`
//! - `dims`: the number of voxels along each axis
//! - `voxelCount` and `voxelSha256`
//!
//! These keys are optional:
//!
//! - `spacing`: one number for each axis
//! - `affine_RAS`: the matrix from voxel indices to positions, as four rows of four numbers
//! - `slope`: the factor of the scaling, which is 1 for a file without scaling. It also needs
//!   `intercept`, which is then 0.
//! - `spatial_units`: `unknown`, `meter`, `mm` or `micron`
//! - `time_units`: `unknown`, `sec`, `msec`, `usec`, `hz`, `ppm` or `rads`
//!
//! Only files of the Neuroimaging Informatics Technology Initiative (NIfTI) can have the two unit
//! keys. `affine_RAS` and the first three values of `spacing` are in `spatial_units`. The fourth
//! value of `spacing` is in `time_units`.
//!
//! The fourth spacing of a Massachusetts General Hospital (MGH) file is in milliseconds. All other
//! values without a unit key are in the units that `neuroimg::read` returns.
//!
//! # Role `cifti`
//!
//! `expected` needs these keys:
//!
//! - `rows`, `cols`, `data_sha256` and `places_sha256`
//! - `brain_models`: a list of objects with `structure`, `offset` and `count`
//! - `maps`: the serialized `neuroimg::cifti::Maps`, such as
//!   `{"kind": "scalars", "names": ["thickness"]}`. In `tables`, each label is a list such as
//!   `[1, "area", [1, 0, 0, 1]]`, with the key, the name and the color.
//! - `geometry`: an object with `volume_shape`, `voxel_to_world` and `surface_sizes`. The first two
//!   are the three axis lengths and the matrix in millimeters, or `null` without voxels. The third
//!   holds the number of vertices by structure name.
//! - `place_samples`: a list of objects with a matrix row and its place. `index` is the zero-based
//!   row. `place` is `{"kind": "voxel", "value": [3, 1, 2]}` or
//!   `{"kind": "surface", "value": {"structure": "CIFTI_STRUCTURE_CORTEX_LEFT", "vertex": 5}}`.
//!
//! # Role `gifti`
//!
//! `expected` needs `triangle_count` and `triangles_sha256`. The test reads the vertices only when
//! `expected` has a `vertex_count`. It then needs two more keys:
//!
//! - `vertices_sha256`
//! - `coordinate_systems`: a list of objects with `data_space`, `transformed_space` and
//!   `transform`, a matrix of four rows
//!
//! With `vertex_count`, the keys `metadata`, `pointset_metadata` and `triangle_metadata` are
//! optional. Each is an object that holds text by name.

use neuroimg::cifti::{DenseCifti, Grayordinate};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Returns the canonical path of a file that `relative` identifies inside `root`.
fn resolve_inside(root: &Path, relative: &str) -> PathBuf {
    let path = Path::new(relative);
    assert!(!path.as_os_str().is_empty());
    assert!(
        path.components()
            .all(|part| matches!(part, Component::Normal(_)))
    );
    assert!(!relative.contains(':'));
    let canonical = root.join(path).canonicalize().unwrap();
    assert!(canonical.starts_with(root));
    assert!(canonical.is_file());
    canonical
}

fn assert_close(actual: &[f64], expected: &Value) {
    let values = expected.as_array().expect("numeric array");
    assert_eq!(actual.len(), values.len());
    for (actual, expected) in actual.iter().zip(values) {
        let expected = expected.as_f64().expect("numeric value");
        assert!((actual - expected).abs() <= 1e-4 * expected.abs().max(1.0));
    }
}

fn assert_matrix_close(actual: &[[f64; 4]; 4], expected: &Value) {
    let rows = expected.as_array().expect("matrix rows");
    assert_eq!(rows.len(), 4);
    for (row, expected) in actual.iter().zip(rows) {
        assert_close(row, expected);
    }
}

fn check_volume(path: &Path, expected: &Value) {
    let image = neuroimg::read(path).unwrap();
    assert_eq!(image.format.name(), expected["format"]);
    assert_eq!(json!(image.dims), expected["dims"]);
    assert_eq!(image.voxel_type.name(), expected["elementType"]);
    if let Some(stored) = expected.get("storedSha256") {
        use neuroimg::volume::VoxelType;
        let mut digest = Sha256::new();
        match image.voxel_type {
            VoxelType::I64 => {
                for value in image.stored_voxels::<i64>().unwrap() {
                    digest.update(value.to_le_bytes());
                }
            }
            VoxelType::U64 => {
                for value in image.stored_voxels::<u64>().unwrap() {
                    digest.update(value.to_le_bytes());
                }
            }
            other => panic!("Unexpected voxel type for storedSha256: {other:?}"),
        }
        assert_eq!(hex(&digest.finalize()), stored.as_str().unwrap());
    }
    let values = image.values().unwrap();
    assert_eq!(
        values.len() as u64,
        expected["voxelCount"].as_u64().unwrap()
    );
    let mut digest = Sha256::new();
    for value in values {
        digest.update(value.to_le_bytes());
    }
    assert_eq!(hex(&digest.finalize()), expected["voxelSha256"]);
    // The manifest holds the units of the file. The reader returns millimeters and seconds.
    let millimeters = match expected["spatial_units"].as_str() {
        Some("meter") => 1000.0,
        Some("micron") => 0.001,
        _ => 1.0,
    };
    let seconds = match expected["time_units"].as_str() {
        Some("msec") => 1e-3,
        Some("usec") => 1e-6,
        _ if image.format == neuroimg::volume::Format::Mgh => 1e-3,
        _ => 1.0,
    };
    if let Some(spacing) = expected.get("spacing") {
        let mut stored = image.spacing.clone();
        for length in stored.iter_mut().take(3) {
            *length /= millimeters;
        }
        if let Some(time) = stored.get_mut(3) {
            *time /= seconds;
        }
        assert_close(&stored, spacing);
    }
    if let Some(affine) = expected.get("affine_RAS") {
        let mut stored = image.geometry.affine.expect("volume affine");
        for length in stored[..3].iter_mut().flatten() {
            *length /= millimeters;
        }
        assert_matrix_close(&stored, affine);
    }
    if let Some(slope) = expected.get("slope").and_then(Value::as_f64) {
        let scale = image.scale.unwrap_or(neuroimg::volume::Scale {
            slope: 1.0,
            intercept: 0.0,
        });
        assert_eq!(scale.slope, slope);
        assert_eq!(scale.intercept, expected["intercept"].as_f64().unwrap());
    }
    if expected.get("spatial_units").is_some() || expected.get("time_units").is_some() {
        let units = &image
            .header
            .fields
            .iter()
            .find(|(name, _)| name == "xyzt_units")
            .expect("NIfTI units")
            .1;
        for (field, label) in [("spatial_units", "space"), ("time_units", "time")] {
            let Some(unit) = expected.get(field).and_then(Value::as_str) else {
                continue;
            };
            let unit = match unit {
                "meter" => "meters",
                "mm" => "millimeters",
                "micron" => "micrometers",
                "sec" => "seconds",
                "msec" => "milliseconds",
                "usec" => "microseconds",
                "hz" => "hertz",
                "rads" => "rad/s",
                other => other,
            };
            assert!(units.contains(&format!("{label}: {unit}")));
        }
    }
}

/// Converts a grayordinate to the JSON form that the manifest uses.
fn grayordinate_to_json(grayordinate: &Grayordinate) -> Value {
    match grayordinate {
        Grayordinate::Vertex { structure, vertex } => {
            json!({"kind":"surface","value":{"structure":structure,"vertex":vertex}})
        }
        Grayordinate::Voxel(voxel) => json!({"kind":"voxel","value":voxel}),
    }
}

fn check_cifti(path: &Path, expected: &Value) {
    let image = DenseCifti::open(path).unwrap();
    assert_eq!(image.rows() as u64, expected["rows"].as_u64().unwrap());
    assert_eq!(image.columns() as u64, expected["cols"].as_u64().unwrap());
    let mut digest = Sha256::new();
    image
        .for_each_row::<neuroimg::Error>(|_, row| {
            for value in row {
                digest.update(value.to_le_bytes());
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(hex(&digest.finalize()), expected["data_sha256"]);
    let models: Vec<_> = image
        .brain_models()
        .iter()
        .map(|model| {
            json!({
                "structure":model.structure,"offset":model.offset,"count":model.count
            })
        })
        .collect();
    assert_eq!(json!(models), expected["brain_models"]);
    let mut expected_maps = expected["maps"].clone();
    if let Some(tables) = expected_maps.get_mut("tables") {
        for label in tables.as_array_mut().expect("tables").iter_mut() {
            for label in label.as_array_mut().expect("table") {
                *label = json!({"key": label[0], "name": label[1], "rgba": label[2]});
            }
        }
    }
    let expected_maps: neuroimg::cifti::Maps = serde_json::from_value(expected_maps).unwrap();
    assert_eq!(image.maps(), &expected_maps);
    let actual = image.geometry();
    let geometry = &expected["geometry"];
    assert_eq!(json!(actual.volume_shape), geometry["volume_shape"]);
    assert_eq!(json!(actual.vertex_counts), geometry["surface_sizes"]);
    if let Some(affine) = actual.volume_affine {
        assert_matrix_close(&affine, &geometry["voxel_to_world"]);
    } else {
        assert!(geometry["voxel_to_world"].is_null());
    }
    let grayordinates = image.grayordinates();
    let mut digest = Sha256::new();
    for grayordinate in grayordinates {
        match grayordinate {
            Grayordinate::Vertex { structure, vertex } => {
                digest.update(b"S");
                digest.update(u32::try_from(structure.len()).unwrap().to_le_bytes());
                digest.update(structure.as_bytes());
                digest.update(u64::try_from(*vertex).unwrap().to_le_bytes());
            }
            Grayordinate::Voxel(voxel) => {
                digest.update(b"V");
                for &index in voxel {
                    digest.update(i64::try_from(index).unwrap().to_le_bytes());
                }
            }
        }
    }
    assert_eq!(hex(&digest.finalize()), expected["places_sha256"]);
    for sample in expected["place_samples"].as_array().expect("place samples") {
        let index = sample["index"].as_u64().unwrap() as usize;
        assert_eq!(grayordinate_to_json(&grayordinates[index]), sample["place"]);
    }
}

fn check_gifti(path: &Path, expected: &Value) {
    let triangles = if expected.get("vertex_count").is_some() {
        let image = neuroimg::gifti::read(path).unwrap();
        assert_eq!(
            image.vertices.len() as u64,
            expected["vertex_count"].as_u64().unwrap()
        );
        let mut digest = Sha256::new();
        for value in image.vertices.iter().flatten() {
            digest.update(f64::from(*value).to_le_bytes());
        }
        assert_eq!(hex(&digest.finalize()), expected["vertices_sha256"]);
        let systems: Vec<_> = image
            .coordinate_systems
            .iter()
            .map(|system| {
                json!({
                    "data_space": system.data_space,
                    "transformed_space": system.transformed_space,
                    "transform": system.transform
                })
            })
            .collect();
        assert_eq!(json!(systems), expected["coordinate_systems"]);
        for (name, metadata) in [
            ("metadata", &image.metadata),
            ("pointset_metadata", &image.pointset_metadata),
            ("triangle_metadata", &image.triangle_metadata),
        ] {
            if let Some(expected) = expected.get(name) {
                assert_eq!(json!(metadata), *expected);
            }
        }
        image.triangles
    } else {
        neuroimg::gifti::read_triangles(path).unwrap()
    };
    assert_eq!(
        triangles.len() as u64,
        expected["triangle_count"].as_u64().unwrap()
    );
    let mut digest = Sha256::new();
    for value in triangles.iter().flatten() {
        digest.update(u64::try_from(*value).unwrap().to_le_bytes());
    }
    assert_eq!(hex(&digest.finalize()), expected["triangles_sha256"]);
}

#[test]
#[ignore = "requires NEUROIMG_TEST_DATA pointing to external test data"]
fn external_files_match_independent_readers() {
    let root = std::env::var_os("NEUROIMG_TEST_DATA")
        .map(PathBuf::from)
        .expect("NEUROIMG_TEST_DATA is not set")
        .canonicalize()
        .unwrap();
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["schema_version"], 1);
    let mut checked = 0usize;
    let mut failures = Vec::new();
    for source in manifest["sources"].as_array().expect("sources") {
        for file in source["files"].as_array().expect("files") {
            let license = file
                .get("license_record")
                .unwrap_or(&source["license_record"]);
            let path = resolve_inside(&root, license["path"].as_str().unwrap());
            assert_eq!(
                hex(&Sha256::digest(std::fs::read(path).unwrap())),
                license["sha256"]
            );
            let path = resolve_inside(&root, file["vendorPath"].as_str().unwrap());
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(bytes.len() as u64, file["bytes"].as_u64().unwrap());
            assert_eq!(hex(&Sha256::digest(&bytes)), file["sha256"]);
            let expected = &file["expected"];
            println!("Checking {}", path.display());
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    match file["role"].as_str().expect("role") {
                        "volume" => {
                            check_volume(&path, expected);
                            checked += 1;
                        }
                        "cifti" => {
                            check_cifti(&path, expected);
                            checked += 1;
                        }
                        "gifti" => {
                            check_gifti(&path, expected);
                            checked += 1;
                        }
                        "invalid" => {
                            assert_eq!(expected["read_error"], true);
                            let failed = match file["decoder"].as_str().expect("decoder") {
                                "volume" => neuroimg::read(&path).is_err(),
                                "cifti" => DenseCifti::open(&path).is_err(),
                                "gifti" => neuroimg::gifti::read(&path).is_err(),
                                _ => panic!("unsupported decoder"),
                            };
                            assert!(failed);
                            checked += 1;
                        }
                        "data" => {}
                        _ => panic!("unsupported role"),
                    }
                }));
            if result.is_err() {
                failures.push(path.display().to_string());
            }
        }
    }
    assert!(failures.is_empty(), "External files failed: {failures:#?}");
    assert!(checked > 0);
    println!("Verified {checked} external files.");
}
