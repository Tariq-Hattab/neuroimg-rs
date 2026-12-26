// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests reading and writing files in three formats through the public API:
//!
//! - Connectivity Informatics Technology Initiative (CIFTI)
//! - Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI)
//! - Neuroimaging Informatics Technology Initiative (NIfTI)
//!
//! Some tests write damaged files, and others read files from `test_data`.

use neuroimg::cifti::{
    BrainModelKind, BrainModelSpecification, DenseCifti, Grayordinate, Label, Maps, Specification,
};
use neuroimg::nifti::{self, Version};
use neuroimg::volume::{Format, Geometry, ReferenceSpace, Scale, Volume, VoxelType};
use std::path::{Path, PathBuf};

/// Creates a temporary folder that stays after the test, and prints its path.
fn create_kept_output_dir() -> PathBuf {
    let output = tempfile::tempdir().unwrap().keep();
    println!("Test output: {}", output.display());
    output
}

/// Compresses the bytes into one gzip member.
fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut stream = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    stream.write_all(bytes).unwrap();
    stream.finish().unwrap()
}

/// Returns a copy of a CIFTI file with edited Extensible Markup Language (XML) text.
///
/// The file is little-endian NIfTI-2 with one header extension.
fn edit_cifti_xml(file: &[u8], edit: impl FnOnce(&str) -> String) -> Vec<u8> {
    // Byte 168 holds `vox_offset` (nifti2.h). The size and the code of the extension are at byte
    // 544, and its text ends with zero bytes.
    let start = usize::try_from(i64::from_le_bytes(file[168..176].try_into().unwrap())).unwrap();
    let text = std::str::from_utf8(&file[552..start]).unwrap();
    let mut xml = edit(text.trim_end_matches('\0')).into_bytes();
    let size = (8 + xml.len()).next_multiple_of(16);
    xml.resize(size - 8, 0);
    let mut bytes = file[..544].to_vec();
    bytes[168..176].copy_from_slice(&(544 + size as u64).to_le_bytes());
    bytes.extend(i32::try_from(size).unwrap().to_le_bytes());
    bytes.extend(&file[548..552]);
    bytes.extend(xml);
    bytes.extend(&file[start..]);
    bytes
}

/// Replaces the first `from` in the text, which must contain it.
fn replace_first(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

/// Builds one entry of a label table.
fn label(key: i32, name: &str, rgba: [f32; 4]) -> Label {
    Label {
        key,
        name: name.into(),
        rgba,
    }
}

/// Describes five dense rows: two left vertices, one right vertex and two thalamus voxels.
fn dense_specification(maps: Maps) -> Specification {
    Specification {
        brain_models: vec![
            BrainModelSpecification::Surface {
                structure: "CORTEX_LEFT".into(),
                vertices: vec![0, 3],
                vertex_count: 5,
            },
            BrainModelSpecification::Surface {
                structure: "CORTEX_RIGHT".into(),
                vertices: vec![1],
                vertex_count: 4,
            },
            BrainModelSpecification::Voxels {
                structure: "THALAMUS_LEFT".into(),
                voxels: vec![[1, 0, 1], [2, 1, 0]],
            },
        ],
        maps,
        volume_affine: Some([
            [2., 0., 0., -10.],
            [0., 3., 0., -20.],
            [0., 0., 4., -30.],
            [0., 0., 0., 1.],
        ]),
        volume_shape: Some([4, 3, 2]),
    }
}

#[test]
fn series_preserves_order_geometry_and_sampling() {
    let root = create_kept_output_dir();
    let path = root.join("series.dtseries.nii");
    let values: Vec<_> = (0..15).map(|n| n as f32 / 2.).collect();
    let specification = dense_specification(Maps::Series {
        start: 1.5,
        step: 0.8,
        count: 3,
    });
    let image = DenseCifti::create(&path, &specification, &values).unwrap();
    assert_eq!((image.rows(), image.columns()), (5, 3));
    assert_eq!(image.read_rows(0, 5).unwrap(), values);
    assert_eq!(image.read_column(1).unwrap(), [0.5, 2., 3.5, 5., 6.5]);
    assert_eq!(image.time_step(), Some(0.8));
    assert_eq!(image.geometry().volume_affine, specification.volume_affine);
    assert_eq!(image.geometry().volume_shape, Some([4, 3, 2]));
    assert_eq!(
        image.geometry().vertex_counts["CIFTI_STRUCTURE_CORTEX_LEFT"],
        5
    );
    assert_eq!(image.grayordinates()[3], Grayordinate::Voxel([1, 0, 1]));
    assert!(image.read_rows(4, 2).is_err());
    assert!(image.read_column(3).is_err());
    let original = std::fs::read(&path).unwrap();
    assert!(DenseCifti::create(&path, &specification, &values).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    // A rejected overwrite must leave the open image readable.
    assert_eq!(image.read_column(0).unwrap(), [0., 1.5, 3., 4.5, 6.]);
}

#[test]
fn cifti_row_ranges_cross_block_ends_and_allow_backwards_reads() {
    let path = create_kept_output_dir().join("blocks.dtseries.nii");
    // The first 1 MiB block ends inside a row. The last block is partial.
    let width = 65_537;
    let series = dense_specification(Maps::Series {
        start: 0.,
        step: 1.,
        count: width,
    });
    let values: Vec<_> = (0..5 * width).map(|i| i as f32 - 100.).collect();
    let image = DenseCifti::create(&path, &series, &values).unwrap();
    assert_eq!(image.read_rows(1, 4).unwrap(), values[width..]);
    assert_eq!(image.read_rows(0, 2).unwrap(), values[..2 * width]);
    assert_eq!(image.read_rows(4, 1).unwrap(), values[4 * width..]);
    assert_eq!(image.read_rows(0, 5).unwrap(), values);
    assert!(image.read_rows(0, 0).is_err());
    assert!(image.read_rows(usize::MAX, 1).is_err());
}

#[test]
fn for_each_row_counts_rows_across_reads_and_stops_at_an_error() {
    let path = create_kept_output_dir().join("wide.dtseries.nii");
    // One read of at most 16 MiB holds four of the five rows.
    let width = 1_000_003;
    let series = dense_specification(Maps::Series {
        start: 0.,
        step: 1.,
        count: width,
    });
    let values: Vec<_> = (0..5)
        .flat_map(|row| std::iter::repeat_n(row as f32, width))
        .collect();
    let image = DenseCifti::create(&path, &series, &values).unwrap();
    let mut visited = Vec::new();
    image
        .for_each_row::<neuroimg::Error>(|index, row| {
            assert_eq!(row.len(), width);
            assert!(row.iter().all(|&value| value == index as f32), "{index}");
            visited.push(index);
            Ok(())
        })
        .unwrap();
    assert_eq!(visited, [0, 1, 2, 3, 4]);

    visited.clear();
    let error = image
        .for_each_row(|index, _| {
            visited.push(index);
            if index == 1 {
                return Err(neuroimg::Error::Failed("stop at row 1".into()));
            }
            Ok(())
        })
        .unwrap_err();
    assert_eq!(error.to_string(), "stop at row 1");
    assert_eq!(visited, [0, 1]);

    // The closure can fail with an error type of another library.
    let error = image
        .for_each_row::<Box<dyn std::error::Error>>(|index, _| {
            "x".parse::<usize>()?;
            panic!("row {index} was not stopped");
        })
        .unwrap_err();
    assert!(error.is::<std::num::ParseIntError>(), "{error}");
}

#[test]
fn cifti_clones_and_threads_read_the_same_values() {
    let folder = create_kept_output_dir();
    let path = folder.join("plain.dtseries.nii");
    let series = dense_specification(Maps::Series {
        start: 0.,
        step: 1.,
        count: 3,
    });
    let values: Vec<_> = (0..15).map(|n| n as f32).collect();
    DenseCifti::create(&path, &series, &values).unwrap();
    // A read of an earlier row restarts the decompression.
    let compressed = folder.join("compressed.dtseries.nii.gz");
    std::fs::write(&compressed, gzip(&std::fs::read(&path).unwrap())).unwrap();
    let image = DenseCifti::open(&compressed).unwrap();
    let read = |image: &DenseCifti, thread: usize| {
        for round in 0..50 {
            let start = (thread + round) % 5;
            let count = 1 + round % (5 - start);
            let expected = &values[start * 3..(start + count) * 3];
            assert_eq!(image.read_rows(start, count).unwrap(), expected);
            let column = (thread + round) % 3;
            let expected: Vec<_> = values.iter().skip(column).step_by(3).copied().collect();
            assert_eq!(image.read_column(column).unwrap(), expected);
        }
    };
    std::thread::scope(|scope| {
        for thread in 0..4 {
            let image = &image;
            scope.spawn(move || read(image, thread));
        }
    });
    std::thread::scope(|scope| {
        for thread in 0..4 {
            let clone = image.clone();
            scope.spawn(move || read(&clone, thread));
        }
        // The file must stay open for the clones.
        drop(image);
    });
}

#[test]
fn cifti_rows_decode_scaled_big_endian_gzip_and_reject_short_reads() {
    let root = create_kept_output_dir();
    let template = root.join("template.dtseries.nii");
    let series = dense_specification(Maps::Series {
        start: 0.,
        step: 1.,
        count: 3,
    });
    DenseCifti::create(&template, &series, &[0.; 15]).unwrap();

    // Keep the XML text. Convert the numeric NIfTI-2 fields and the extension prefix to big-endian.
    let mut bytes = std::fs::read(&template).unwrap();
    let offset = usize::try_from(i64::from_le_bytes(bytes[168..176].try_into().unwrap())).unwrap();
    assert_eq!(bytes.len(), offset + 15 * 4);
    bytes.truncate(offset);
    for (range, size) in [
        (0..4, 4),
        (12..16, 2),
        (16..240, 8),
        (344..352, 4),
        (352..496, 8),
        (496..508, 4),
        (544..552, 4),
    ] {
        for field in bytes[range].chunks_exact_mut(size) {
            field.reverse();
        }
    }
    bytes[12..14].copy_from_slice(&4_i16.to_be_bytes()); // NIFTI_TYPE_INT16
    bytes[14..16].copy_from_slice(&16_i16.to_be_bytes());
    bytes[176..184].copy_from_slice(&(-0.5_f64).to_be_bytes());
    bytes[184..192].copy_from_slice(&2.25_f64.to_be_bytes());
    for sample in -7_i16..=7 {
        bytes.extend_from_slice(&sample.to_be_bytes());
    }
    let write_gzip = |name: &str, payload: &[u8]| {
        let path = root.join(name);
        std::fs::write(&path, gzip(payload)).unwrap();
        DenseCifti::open(&path)
    };
    let image = write_gzip("scaled.dtseries.nii.gz", &bytes).unwrap();
    let expected: Vec<_> = (-7_i16..=7).map(|v| 2.25 - 0.5 * f32::from(v)).collect();
    assert_eq!(image.read_rows(2, 3).unwrap(), expected[6..]);
    assert_eq!(image.read_rows(0, 2).unwrap(), expected[..6]);
    assert_eq!(
        image.read_column(1).unwrap(),
        [5.25, 3.75, 2.25, 0.75, -0.75]
    );
    assert_eq!(image.read_rows(1, 3).unwrap(), expected[3..12]);

    assert!(write_gzip("short.dtseries.nii.gz", &bytes[..bytes.len() - 1]).is_err());

    // Damage that leaves the size unchanged fails the checksum. The last 8 bytes hold it.
    let intact = std::fs::read(root.join("scaled.dtseries.nii.gz")).unwrap();
    let mut damaged = intact.clone();
    damaged[intact.len() - 8] ^= 1;
    for (name, bytes) in [
        ("checksum.dtseries.nii.gz", &damaged[..]),
        ("trailer.dtseries.nii.gz", &intact[..intact.len() - 8]),
    ] {
        let path = root.join(name);
        std::fs::write(&path, bytes).unwrap();
        assert!(DenseCifti::open(&path).is_err(), "{name}");
    }

    // A file can hold several gzip members, and zlib ignores other bytes after them.
    let (start, end) = bytes.split_at(700);
    let parts = [gzip(start), gzip(end)].concat();
    for (name, file) in [
        ("one", &intact),
        ("parts", &parts),
        ("uncompressed", &bytes),
    ] {
        for padding in [0, 1, 2, 512] {
            let path = root.join(format!("{name}_{padding}.dtseries.nii.gz"));
            std::fs::write(&path, [file, &vec![0; padding][..]].concat()).unwrap();
            let image = DenseCifti::open(&path).unwrap();
            assert_eq!(image.read_rows(0, 5).unwrap(), expected, "{name} {padding}");
        }
    }
    let path = root.join("cut.dtseries.nii.gz");
    std::fs::write(&path, &parts[..parts.len() - 1]).unwrap();
    assert!(DenseCifti::open(&path).is_err());
}

#[test]
fn scalar_and_label_maps_keep_axes_and_tables() {
    let root = create_kept_output_dir();
    let template = DenseCifti::create(
        root.join("template.dscalar.nii"),
        &dense_specification(Maps::Scalars {
            names: vec!["networks".into()],
        }),
        &[0.; 5],
    )
    .unwrap();
    let labels = [
        label(0, "unknown", [0., 0., 0., 0.]),
        label(1, "network", [1., 0.5, 0., 1.]),
    ];
    let output = root.join("labels.dlabel.nii");
    template
        .write_label_map(&output, "networks", &labels, &[0., 1., 1., 0., 1.])
        .unwrap();
    let image = DenseCifti::open(&output).unwrap();
    assert_eq!(image.read_column(0).unwrap(), [0., 1., 1., 0., 1.]);
    assert_eq!(image.maps().names(), ["networks"]);
    assert_eq!(
        image.maps(),
        &Maps::Labels {
            names: vec!["networks".into()],
            tables: vec![labels.to_vec()]
        }
    );
    let scalar = root.join("scalar.dscalar.nii");
    image
        .write_scalar_map(&scalar, "weights", &[0.1, 0.2, 0.3, 0.4, 0.5])
        .unwrap();
    assert_eq!(
        DenseCifti::open(&scalar).unwrap().read_column(0).unwrap(),
        [0.1, 0.2, 0.3, 0.4, 0.5]
    );
    assert_eq!(image.time_step(), None);
    let series = DenseCifti::create(
        root.join("input.dtseries.nii"),
        &dense_specification(Maps::Series {
            start: 0.,
            step: 1.,
            count: 2,
        }),
        &[0.; 10],
    )
    .unwrap();
    assert!(series.maps().names().is_empty());
    let scalars = root.join("mean.dscalar.nii");
    let means = [0., 1., 2., 3., 4.];
    series.write_scalar_map(&scalars, "mean", &means).unwrap();
    let keys = root.join("sign.dlabel.nii");
    let values = [0., 1., 1., 1., 1.];
    series
        .write_label_map(&keys, "sign", &labels, &values)
        .unwrap();
    for (path, name, values) in [(scalars, "mean", means), (keys, "sign", values)] {
        let map = DenseCifti::open(&path).unwrap();
        assert_eq!((map.rows(), map.columns()), (5, 1));
        assert_eq!(map.maps().names(), [name]);
        assert_eq!(map.read_column(0).unwrap(), values);
        assert_eq!(map.geometry(), series.geometry());
        assert_eq!(map.brain_models(), series.brain_models());
    }

    let path = root.join("invalid.dscalar.nii");
    let error = series.write_scalar_map(&path, "short", &[0.; 4]);
    let error = error.unwrap_err().to_string();
    assert!(error.contains("values, but the file has"), "{error}");
    assert!(!path.exists());
    let path = root.join("invalid.dlabel.nii");
    let unknown_key = template.write_label_map(&path, "sign", &labels, &[2.; 5]);
    assert!(unknown_key.is_err());
    assert!(!path.exists());
}

#[test]
fn invalid_axes_fail_before_creating_output() {
    type Change = fn(&mut Specification);

    fn set_voxel(specification: &mut Specification, voxel: [usize; 3]) {
        specification.brain_models[2] = BrainModelSpecification::Voxels {
            structure: "THALAMUS_LEFT".into(),
            voxels: vec![[0, 0, 0], voxel],
        };
    }
    let path = create_kept_output_dir().join("invalid.dtseries.nii");
    let changes: [(&str, Change); 5] = [
        ("Duplicate surface vertex", |specification| {
            specification.brain_models[0] = BrainModelSpecification::Surface {
                structure: "CORTEX_LEFT".into(),
                vertices: vec![0, 0],
                vertex_count: 5,
            };
        }),
        ("Specification::volume_shape", |specification| {
            specification.volume_shape = None;
        }),
        ("Specification::volume_affine", |specification| {
            specification.volume_affine = None;
        }),
        ("outside the volume", |specification| {
            set_voxel(specification, [0, 0, 2]);
        }),
        ("finite start", |specification| {
            specification.maps = Maps::Series {
                start: f64::NAN,
                step: 1.,
                count: 1,
            };
        }),
    ];
    for (expected, change) in changes {
        let mut specification = dense_specification(Maps::Series {
            start: 0.,
            step: 1.,
            count: 1,
        });
        change(&mut specification);
        let error = DenseCifti::create(&path, &specification, &[0.; 5]).unwrap_err();
        assert!(error.to_string().contains(expected), "{expected}: {error}");
        assert!(!path.exists());
    }
}

#[test]
fn a_structure_can_have_a_surface_model_and_a_voxel_model() {
    let folder = create_kept_output_dir();
    let mut specification = dense_specification(Maps::Scalars {
        names: vec!["map".into()],
    });
    specification.brain_models[2] = BrainModelSpecification::Voxels {
        structure: "CORTEX_LEFT".into(),
        voxels: vec![[1, 0, 1], [2, 1, 0]],
    };
    let source = folder.join("source.dscalar.nii");
    let image = DenseCifti::create(&source, &specification, &[1.; 5]).unwrap();
    let models = image.brain_models();
    assert_eq!(models[0].structure, models[2].structure);
    assert_eq!(models[0].kind, BrainModelKind::Surface { vertex_count: 5 });
    assert_eq!(models[2].kind, BrainModelKind::Voxels);

    let scalars = folder.join("scalars.dscalar.nii");
    image.write_scalar_map(&scalars, "twos", &[2.; 5]).unwrap();
    let labels = folder.join("labels.dlabel.nii");
    let table = [label(2, "area", [1.; 4])];
    image
        .write_label_map(&labels, "areas", &table, &[2.; 5])
        .unwrap();
    for path in [scalars, labels] {
        let copy = DenseCifti::open(&path).unwrap();
        assert_eq!(copy.brain_models(), models);
        assert_eq!(copy.grayordinates(), image.grayordinates());
        assert_eq!(copy.read_column(0).unwrap(), [2.; 5]);
    }
}

#[test]
fn cifti_output_names_cannot_end_in_gz() {
    let folder = create_kept_output_dir();
    let specification = dense_specification(Maps::Scalars {
        names: vec!["map".into()],
    });
    let source = folder.join("source.dscalar.nii");
    let image = DenseCifti::create(&source, &specification, &[1.; 5]).unwrap();
    let table = [label(1, "area", [1.; 4])];
    for name in ["map.dscalar.nii.gz", "MAP.DSCALAR.NII.GZ"] {
        let path = folder.join(name);
        for result in [
            DenseCifti::create(&path, &specification, &[1.; 5]).map(drop),
            image.write_scalar_map(&path, "map", &[1.; 5]),
            image.write_label_map(&path, "map", &table, &[1.; 5]),
        ] {
            let error = result.unwrap_err().to_string();
            assert!(
                error.contains("CIFTI output cannot end in .gz"),
                "{name}: {error}"
            );
            assert!(!path.exists(), "{name}");
        }
    }
}

#[test]
fn cifti_times_and_voxel_sizes_far_from_one_keep_their_unit() {
    let folder = create_kept_output_dir();
    // The exponents give the power of ten that turns the stored numbers into seconds and meters.
    for (name, start, step, series_exponent, spacing, meter_exponent) in [
        ("small", 0.5, 0.002, -3, 0.01, -6),
        ("large", 1000., 100., 3, 100., 0),
    ] {
        let mut specification = dense_specification(Maps::Series {
            start,
            step,
            count: 2,
        });
        let affine = [
            [spacing, 0., 0., -5. * spacing],
            [0., 2. * spacing, 0., 3. * spacing],
            [0., 0., 3. * spacing, 0.],
            [0., 0., 0., 1.],
        ];
        specification.volume_affine = Some(affine);
        let path = folder.join(format!("{name}.dtseries.nii"));
        let image = DenseCifti::create(&path, &specification, &[0.; 10]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for attribute in [
            format!("SeriesExponent=\"{series_exponent}\""),
            format!("MeterExponent=\"{meter_exponent}\""),
        ] {
            assert!(text.contains(&attribute), "{name}: {attribute}");
        }
        let Maps::Series { start: first, .. } = image.maps() else {
            panic!("{name}: {:?}", image.maps());
        };
        let times = [*first, image.time_step().unwrap()];
        assert_all_close(times, &serde_json::json!([start, step]));
        let stored = image.geometry().volume_affine.unwrap();
        let stored = stored.into_iter().flatten();
        assert_all_close(stored, &serde_json::json!(affine));
    }
}

fn sample_volume() -> Volume {
    let data = (-3i16..5).flat_map(i16::to_le_bytes).collect();
    let mut volume = Volume::new(vec![2, 2, 2], vec![2., 3., 4.], VoxelType::I16, data).unwrap();
    volume.scale = Some(Scale {
        slope: 2.,
        intercept: -5.,
    });
    volume.geometry.space = "RAS".into();
    volume.geometry.affine = Some([
        [2., 0., 0., -10.],
        [0., 3., 0., -20.],
        [0., 0., 4., -30.],
        [0., 0., 0., 1.],
    ]);
    volume
}

#[test]
fn a_new_volume_needs_one_spacing_per_axis_and_all_voxels() {
    let dims = vec![2, 3];
    let volume = Volume::new(dims.clone(), vec![1.; 2], VoxelType::I16, vec![0; 12]).unwrap();
    assert_eq!(volume.values().unwrap(), [0.; 6]);
    assert_eq!((volume.format, volume.scale), (Format::Nifti2, None));
    for (dims, axes, bytes) in [
        (vec![], 0, 2),
        (vec![0, 2], 2, 0),
        (dims.clone(), 3, 12),
        (dims.clone(), 1, 12),
        (dims, 2, 11),
        (vec![usize::MAX, 2], 2, 0),
    ] {
        let error = Volume::new(dims, vec![1.; axes], VoxelType::I16, vec![0; bytes]);
        assert!(
            matches!(error, Err(neuroimg::VolumeError::Malformed(_))),
            "{axes} axes, {bytes} bytes: {error:?}"
        );
    }
}

#[test]
fn serialized_keys_are_camel_case_and_read_back() {
    let folder = create_kept_output_dir();
    let maps = Maps::Labels {
        names: vec!["areas".into()],
        tables: vec![vec![label(1, "area", [1., 0., 0., 1.])]],
    };
    let specification = dense_specification(maps.clone());
    let path = folder.join("areas.dlabel.nii");
    let image = DenseCifti::create(&path, &specification, &[1.; 5]).unwrap();
    let json = serde_json::to_value(image.maps()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "kind": "labels",
            "names": ["areas"],
            "tables": [[{"key": 1, "name": "area", "rgba": [1.0, 0.0, 0.0, 1.0]}]],
        })
    );
    assert_eq!(serde_json::from_value::<Maps>(json).unwrap(), maps);
    assert_eq!(
        serde_json::json!([image.brain_models()[0], image.brain_models()[2]]),
        serde_json::json!([
            {
                "structure": "CIFTI_STRUCTURE_CORTEX_LEFT",
                "offset": 0,
                "count": 2,
                "kind": "surface",
                "vertexCount": 5,
            },
            {
                "structure": "CIFTI_STRUCTURE_THALAMUS_LEFT",
                "offset": 3,
                "count": 2,
                "kind": "voxels",
            },
        ])
    );
    assert_eq!(
        serde_json::json!([image.grayordinates()[1], image.grayordinates()[3]]),
        serde_json::json!([
            {
                "kind": "vertex",
                "value": {"structure": "CIFTI_STRUCTURE_CORTEX_LEFT", "vertex": 3},
            },
            {"kind": "voxel", "value": [1, 0, 1]},
        ])
    );
    let geometry = serde_json::json!(image.geometry());
    assert_eq!(geometry["volumeShape"], serde_json::json!([4, 3, 2]));
    assert_eq!(geometry["vertexCounts"]["CIFTI_STRUCTURE_CORTEX_RIGHT"], 4);
    let specification = serde_json::json!(specification);
    assert_eq!(specification["brainModels"][0]["vertexCount"], 5);

    let volume = serde_json::json!(sample_volume());
    assert_eq!(volume["voxelType"], "int16");
    assert_eq!(volume["header"]["extensionBytes"], 0);
    assert_eq!(volume.get("data"), None);

    let (folder, _) = nibabel_files();
    let surface = neuroimg::gifti::read(folder.join("mesh.surf.gii")).unwrap();
    let json = serde_json::json!(surface);
    let system = &json["coordinateSystems"][0];
    assert_eq!(system["dataSpace"], "NIFTI_XFORM_SCANNER_ANAT");
    assert_eq!(system["transformedSpace"], "NIFTI_XFORM_TALAIRACH");
    let metadata = &json["pointsetMetadata"];
    assert_eq!(metadata["AnatomicalStructurePrimary"], "CortexLeft");
    assert!(json["triangleMetadata"].is_object());
    let copy: neuroimg::gifti::Surface = serde_json::from_value(json).unwrap();
    assert_eq!(copy, surface);
}

#[test]
fn nifti_versions_and_compression_preserve_values_and_affine() {
    let root = create_kept_output_dir();
    let source = sample_volume();
    for (name, version, format) in [
        ("one.nii", Version::One, Format::Nifti1),
        ("two.nii.gz", Version::Two, Format::Nifti2),
    ] {
        let path = root.join(name);
        nifti::write(&path, &source, version).unwrap();
        // The Rust volume reader is independent of the C++ writer.
        let read = neuroimg::read(&path).unwrap();
        assert_eq!(read.format, format);
        assert_eq!(read.dims, source.dims);
        assert_eq!(read.spacing, source.spacing);
        assert_eq!(read.data, source.data);
        assert_eq!(read.values().unwrap(), source.values().unwrap());
        assert_eq!(read.geometry.affine, source.geometry.affine);
        assert_eq!(read.scale, source.scale);
        let original = std::fs::read(&path).unwrap();
        assert!(nifti::write(&path, &source, version).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }
}

#[test]
fn lps_volume_is_written_in_ras_coordinates() {
    let mut source = sample_volume();
    source.geometry.space = "left-posterior-superior".into();
    let path = create_kept_output_dir().join("lps.nii");
    nifti::write(&path, &source, Version::One).unwrap();
    let read = neuroimg::read(&path).unwrap();
    assert_eq!(
        read.geometry.affine.unwrap(),
        [
            [-2., 0., 0., 10.],
            [0., -3., 0., 20.],
            [0., 0., 4., -30.],
            [0., 0., 0., 1.]
        ]
    );
}

#[test]
#[ignore = "requires NEUROIMG_CIFTI_REFERENCE pointing to ones.dscalar.nii from the CiftiLib examples"]
fn ciftilib_example_file_is_read() {
    let path =
        std::env::var_os("NEUROIMG_CIFTI_REFERENCE").expect("NEUROIMG_CIFTI_REFERENCE is not set");
    let image = DenseCifti::open(Path::new(&path)).unwrap();
    assert_eq!((image.rows(), image.columns()), (91282, 1));
    let models = image.brain_models();
    assert_eq!(
        (models.len(), models[0].count, models[1].count),
        (21, 29696, 29716)
    );
    assert_eq!(
        image.geometry().vertex_counts["CIFTI_STRUCTURE_CORTEX_LEFT"],
        32492
    );
    assert_eq!(image.read_column(0).unwrap().len(), 91282);
}

#[test]
fn nonspatial_axes_and_unknown_spaces_are_not_written() {
    let path = create_kept_output_dir().join("invalid.nii");
    let mut nonspatial = sample_volume();
    nonspatial.geometry.affine = None;
    nonspatial.geometry.direction = vec![vec![], vec![1., 0., 0.], vec![0., 1., 0.]];
    let mut missing = nonspatial.clone();
    missing.geometry.direction = vec![vec![1., 0., 0.], vec![0., 1., 0.]];
    let mut initials = sample_volume();
    initials.geometry.space = "XYZ".into();
    let mut words = sample_volume();
    words.geometry.space = "left-posterior-upward".into();
    for (source, expected) in [
        (nonspatial, "must be spatial"),
        (missing, "must be spatial"),
        (initials, "XYZ"),
        (words, "left-posterior-upward"),
    ] {
        let error = nifti::write(&path, &source, Version::One).unwrap_err();
        assert!(error.to_string().contains(expected), "{expected}: {error}");
        assert!(!path.exists());
    }
}

#[test]
fn volumes_without_an_orientation_are_not_given_one() {
    let root = create_kept_output_dir();
    let mut source = sample_volume();
    source.geometry = Geometry::default();
    let mut copies = Vec::new();
    for version in [Version::One, Version::Two] {
        let path = root.join(format!("{version:?}.nii"));
        nifti::write(&path, &source, version).unwrap();
        let copy = neuroimg::read(&path).unwrap();
        for code in ["sform_code", "qform_code"] {
            let (_, value) = copy
                .header
                .fields
                .iter()
                .find(|(name, _)| name == code)
                .unwrap();
            assert!(value.starts_with('0'), "{code} is {value}");
        }
        assert_eq!(copy.geometry.affine, None);
        assert_eq!(copy.spacing, source.spacing);
        assert_eq!(copy.data, source.data);
        copies.push(copy);
    }
    // The reader gives such a file an identity direction and a zero origin.
    let path = root.join("copy.nii");
    nifti::write(&path, &copies[0], Version::One).unwrap();
    assert_eq!(neuroimg::read(&path).unwrap().geometry.affine, None);

    // A position without a named space could be mirrored, so the caller must name the space.
    source.geometry.origin = vec![10., 20., 30.];
    let path = root.join("position.nii");
    let error = nifti::write(&path, &source, Version::One).unwrap_err();
    assert!(error.to_string().contains("Geometry::space"), "{error}");
    assert!(!path.exists());
    source.geometry.space = "LPS".into();
    nifti::write(&path, &source, Version::One).unwrap();
    let affine = neuroimg::read(&path).unwrap().geometry.affine.unwrap();
    assert_eq!(affine.map(|row| row[3]), [-10., -20., 30., 1.]);

    // NaN marks an axis without a stated position. Nearly Raw Raster Data (NRRD) files can state
    // only a start time.
    source.geometry.origin = vec![f64::NAN, f64::NAN, f64::NAN, 5.];
    for (space, expected) in [("", None), ("RAS", Some([0., 0., 0., 1.]))] {
        source.geometry.space = space.into();
        let path = root.join(format!("start-time{space}.nii"));
        nifti::write(&path, &source, Version::One).unwrap();
        let affine = neuroimg::read(&path).unwrap().geometry.affine;
        assert_eq!(affine.map(|matrix| matrix.map(|row| row[3])), expected);
    }
    source.geometry.origin = vec![f64::NAN, 20., 30.];
    let path = root.join("incomplete.nii");
    let error = nifti::write(&path, &source, Version::One).unwrap_err();
    assert!(error.to_string().contains("Geometry::origin"), "{error}");
}

#[test]
fn mgh_files_without_an_orientation_get_the_freesurfer_default() {
    // The header states 2 x 3 x 4 bytes, `goodRASFlag` 0 and voxel sizes that the flag invalidates.
    let mut bytes: Vec<u8> = [1i32, 2, 3, 4, 1, 0, 0]
        .into_iter()
        .flat_map(i32::to_be_bytes)
        .chain([0, 0])
        .chain([9f32; 15].into_iter().flat_map(f32::to_be_bytes))
        .collect();
    bytes.resize(284, 0);
    bytes.extend(0..24);
    let root = create_kept_output_dir();
    let path = root.join("no-orientation.mgh");
    std::fs::write(&path, bytes).unwrap();
    let volume = neuroimg::read(&path).unwrap();
    // The FreeSurfer format page gives voxels of 1 mm along left, inferior and anterior, centered
    // at 0.
    let expected = [
        [-1., 0., 0., 1.],
        [0., 0., 1., -2.],
        [0., -1., 0., 1.5],
        [0., 0., 0., 1.],
    ];
    assert_eq!(volume.spacing, [1., 1., 1.]);
    assert_eq!(volume.geometry.affine, Some(expected));
    let path = root.join("no-orientation.nii");
    nifti::write(&path, &volume, Version::One).unwrap();
    let written = neuroimg::read(&path).unwrap();
    assert_eq!(written.geometry.affine, Some(expected));
}

#[test]
fn voxels_never_start_inside_the_nifti_header() {
    let root = create_kept_output_dir();
    let source = sample_volume();
    // The offset of `vox_offset` is 108 in nifti1.h and 168 in nifti2.h.
    for (version, first) in [(Version::One, 352), (Version::Two, 544)] {
        let path = root.join(format!("{version:?}.nii"));
        nifti::write(&path, &source, version).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), first + source.data.len());
        for offset in [0i16, -5, 8, 100, 348] {
            match version {
                Version::One => {
                    bytes[108..112].copy_from_slice(&f32::from(offset).to_le_bytes());
                }
                Version::Two => {
                    bytes[168..176].copy_from_slice(&i64::from(offset).to_le_bytes());
                }
            }
            let path = root.join(format!("{version:?}{offset}.nii"));
            std::fs::write(&path, &bytes).unwrap();
            let volume = neuroimg::read(&path).unwrap();
            assert_eq!(volume.data, source.data, "{version:?} {offset}");
            let notes = &volume.header.notes;
            assert!(
                notes.iter().any(|note| note.contains("vox_offset")),
                "{version:?} {offset}: {notes:?}"
            );
        }
    }
}

#[test]
fn cifti_matrices_of_128_bit_floats_are_rejected() {
    let root = create_kept_output_dir();
    let path = root.join("template.dscalar.nii");
    let maps = Maps::Scalars {
        names: vec!["map".into()],
    };
    DenseCifti::create(&path, &dense_specification(maps), &[1.; 5]).unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    let offset = bytes.len() - 5 * 4;
    bytes.truncate(offset);
    // The offsets are from nifti2.h: `datatype` and `bitpix`.
    bytes[12..14].copy_from_slice(&1536i16.to_le_bytes());
    bytes[14..16].copy_from_slice(&128i16.to_le_bytes());
    bytes.extend([0; 5 * 16]);
    let path = root.join("float128.dscalar.nii");
    std::fs::write(&path, bytes).unwrap();
    let error = DenseCifti::open(&path).unwrap_err();
    assert!(error.to_string().contains("128-bit"), "{error}");
}

#[test]
fn cifti_names_and_paths_can_hold_unicode() {
    let root = create_kept_output_dir();
    let path = root.join("cortex_左.dscalar.nii");
    let name = "Mémoire & <visual>".to_owned();
    let specification = dense_specification(Maps::Scalars {
        names: vec![name.clone()],
    });
    let image = DenseCifti::create(&path, &specification, &[1.; 5]).unwrap();
    assert_eq!(image.maps().names(), [name]);
    assert_eq!(image.read_column(0).unwrap(), [1.; 5]);
}

#[test]
fn nifti_two_keeps_double_precision_geometry_and_large_integers() {
    let root = create_kept_output_dir();
    let path = root.join("整数.nii.gz");
    let mut source = sample_volume();
    source.voxel_type = VoxelType::U64;
    source.scale = None;
    let values = [0, 1, 1_u64 << 53, (1_u64 << 53) + 1, u64::MAX, 7, 8, 9];
    source.data = values.into_iter().flat_map(u64::to_le_bytes).collect();
    source.geometry.affine.as_mut().unwrap()[0][3] = -10.1234567890123;
    nifti::write(&path, &source, Version::Two).unwrap();
    let actual = neuroimg::read(&path).unwrap();
    assert_eq!(actual.data, source.data);
    assert_eq!(actual.geometry.affine, source.geometry.affine);
}

#[test]
fn nifti_keeps_every_decodable_voxel_type_and_rejects_others() {
    let folder = create_kept_output_dir();
    let mut source = sample_volume();
    source.dims = vec![2, 1, 1];
    source.scale = None;
    // The codes are the `NIFTI_TYPE_` constants of nifti1.h. The values are the smallest and the
    // largest of each type, and 64-bit integers are rounded to the nearest 64-bit float.
    let cases: [(VoxelType, i16, Vec<u8>, [f64; 2]); 10] = [
        (VoxelType::U8, 2, vec![0, 0xff], [0., 255.]),
        (VoxelType::I8, 256, vec![0x80, 0x7f], [-128., 127.]),
        (
            VoxelType::U16,
            512,
            [u16::MIN, u16::MAX].map(u16::to_le_bytes).concat(),
            [0., 65_535.],
        ),
        (
            VoxelType::I16,
            4,
            [i16::MIN, i16::MAX].map(i16::to_le_bytes).concat(),
            [-32_768., 32_767.],
        ),
        (
            VoxelType::U32,
            768,
            [u32::MIN, u32::MAX].map(u32::to_le_bytes).concat(),
            [0., 4_294_967_295.],
        ),
        (
            VoxelType::I32,
            8,
            [i32::MIN, i32::MAX].map(i32::to_le_bytes).concat(),
            [-2_147_483_648., 2_147_483_647.],
        ),
        (
            VoxelType::U64,
            1280,
            [u64::MIN, u64::MAX].map(u64::to_le_bytes).concat(),
            [0., 18_446_744_073_709_551_616.],
        ),
        (
            VoxelType::I64,
            1024,
            [i64::MIN, i64::MAX].map(i64::to_le_bytes).concat(),
            [-9_223_372_036_854_775_808., 9_223_372_036_854_775_808.],
        ),
        (
            VoxelType::F32,
            16,
            [f32::MIN, f32::MAX].map(f32::to_le_bytes).concat(),
            [-3.4028234663852886e38, 3.4028234663852886e38],
        ),
        (
            VoxelType::F64,
            64,
            [f64::MIN, f64::MAX].map(f64::to_le_bytes).concat(),
            [-1.7976931348623157e308, 1.7976931348623157e308],
        ),
    ];
    for (element, code, data, values) in cases {
        source.voxel_type = element;
        source.data = data;
        // The offset of `datatype` is 70 in nifti1.h and 12 in nifti2.h.
        for (version, offset) in [(Version::One, 70), (Version::Two, 12)] {
            let path = folder.join(format!("{}-{version:?}.nii", element.name()));
            nifti::write(&path, &source, version).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(bytes[offset..offset + 2], code.to_le_bytes(), "{element:?}");
            let read = neuroimg::read(&path).unwrap();
            assert_eq!(read.voxel_type, element);
            assert_eq!(read.data, source.data, "{element:?}");
            assert_eq!(read.values().unwrap(), values, "{element:?}");
        }
    }
    for element in [VoxelType::Rgb24, VoxelType::C64] {
        source.voxel_type = element;
        source.data = vec![0; 2 * element.size()];
        assert!(matches!(
            source.values(),
            Err(neuroimg::VolumeError::Unsupported(_))
        ));
        let path = folder.join(format!("{}.nii", element.name()));
        assert!(nifti::write(&path, &source, Version::Two).is_err());
        assert!(!path.exists(), "{element:?}");
    }
}

#[test]
fn gifti_triangles_support_unicode_paths() {
    let root = create_kept_output_dir();
    let path = root.join("三角形.surf.gii");
    std::fs::write(&path,r#"<?xml version="1.0"?>
<GIFTI Version="1.0" NumberOfDataArrays="1">
<DataArray Intent="NIFTI_INTENT_TRIANGLE" DataType="NIFTI_TYPE_INT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="1" Dim1="3" Encoding="ASCII" Endian="LittleEndian" ExternalFileName="" ExternalFileOffset=""><Data>0 1 2</Data></DataArray>
</GIFTI>"#).unwrap();
    assert_eq!(
        neuroimg::gifti::read_triangles(&path).unwrap(),
        vec![[0, 1, 2]]
    );
}

#[test]
fn label_tables_do_not_acquire_an_implicit_zero_key() {
    let root = create_kept_output_dir();
    let maps = Maps::Labels {
        names: vec!["labels".into()],
        tables: vec![vec![label(5, "target", [1., 0., 0., 1.])]],
    };
    let image = DenseCifti::create(
        root.join("sparse.dlabel.nii"),
        &dense_specification(maps.clone()),
        &[5.; 5],
    )
    .unwrap();
    assert_eq!(image.maps(), &maps);
}

#[test]
fn cifti_nifti_and_gifti_accept_long_paths() {
    let root = create_kept_output_dir();
    let path = root
        .join("neuroimaging".repeat(7))
        .join("deep".repeat(20))
        .join("long".repeat(20));
    std::fs::create_dir_all(&path).unwrap();
    assert!(path.to_string_lossy().len() > 260);
    let cifti = path.join("long.dscalar.nii");
    let image = DenseCifti::create(
        &cifti,
        &dense_specification(Maps::Scalars {
            names: vec!["long path".into()],
        }),
        &[1.; 5],
    )
    .unwrap();
    assert_eq!(image.read_column(0).unwrap(), [1.; 5]);
    let original = std::fs::read(&cifti).unwrap();
    assert!(
        DenseCifti::create(
            &cifti,
            &dense_specification(Maps::Scalars {
                names: vec!["other".into()]
            }),
            &[2.; 5]
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&cifti).unwrap(), original);
    let nifti_path = path.join("long.nii.gz");
    let source = sample_volume();
    nifti::write(&nifti_path, &source, Version::Two).unwrap();
    assert_eq!(neuroimg::read(&nifti_path).unwrap().data, source.data);
    let gifti = path.join("long.surf.gii");
    std::fs::write(&gifti, r#"<?xml version="1.0"?>
<GIFTI Version="1.0" NumberOfDataArrays="1">
<DataArray Intent="NIFTI_INTENT_TRIANGLE" DataType="NIFTI_TYPE_INT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="1" Dim1="3" Encoding="ASCII" Endian="LittleEndian" ExternalFileName="" ExternalFileOffset=""><Data>0 1 2</Data></DataArray>
</GIFTI>"#).unwrap();
    assert_eq!(
        neuroimg::gifti::read_triangles(&gifti).unwrap(),
        vec![[0, 1, 2]]
    );
}

#[test]
fn volume_values_reject_data_of_the_wrong_length() {
    let mut incomplete = sample_volume();
    incomplete.data.pop();
    assert!(matches!(
        incomplete.values(),
        Err(neuroimg::VolumeError::Malformed(_))
    ));

    let mut excess = sample_volume();
    excess.data.extend_from_slice(&[0, 0]);
    assert!(matches!(
        excess.values(),
        Err(neuroimg::VolumeError::Malformed(_))
    ));
}

#[test]
fn reserved_nifti_spatial_units_are_reported_without_panicking() {
    let root = create_kept_output_dir();
    let source = sample_volume();
    for unit in 4u8..=7 {
        let path = root.join(format!("reserved-units-{unit}.nii"));
        nifti::write(&path, &source, Version::One).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[123] = unit; // `xyzt_units` in nifti1.h
        std::fs::write(&path, bytes).unwrap();
        let actual = neuroimg::read(&path).unwrap();
        assert_eq!(actual.data, source.data);
        let units = actual
            .header
            .fields
            .iter()
            .find(|(name, _)| name == "xyzt_units")
            .unwrap();
        assert!(units.1.contains("unregistered"));
    }
}

#[test]
fn gifti_surface_roundtrip_preserves_geometry_transforms_and_metadata() {
    use neuroimg::gifti::{self, CoordinateSystem, Surface};
    let mut surface = Surface::new(
        vec![[0.0, 1.0, 2.0], [3.0, 4.0, 5.0], [6.0, 7.0, 8.0]],
        vec![[0, 1, 2]],
    )
    .unwrap();
    surface.coordinate_systems.push(CoordinateSystem {
        data_space: "NIFTI_XFORM_SCANNER_ANAT".into(),
        transformed_space: "NIFTI_XFORM_MNI_152".into(),
        transform: [
            [2.0, 0.0, 0.0, -10.1234567890123],
            [0.0, 3.0, 0.0, -20.0],
            [0.0, 0.0, 4.0, -30.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    });
    surface
        .metadata
        .insert("description".into(), "Mémoire & <visual>".into());
    surface
        .pointset_metadata
        .insert("AnatomicalStructurePrimary".into(), "CortexLeft".into());
    surface
        .triangle_metadata
        .insert("name".into(), "triangles".into());
    let path = create_kept_output_dir().join("surface_左.surf.gii");
    gifti::write(&path, &surface).unwrap();
    assert_eq!(gifti::read(&path).unwrap(), surface);
    assert_eq!(gifti::read_triangles(&path).unwrap(), surface.triangles);
    let original = std::fs::read(&path).unwrap();
    let error = gifti::write(&path, &surface).unwrap_err().to_string();
    assert!(
        error.starts_with("The GIFTI file could not be written"),
        "{error}"
    );
    assert!(error.contains(path.to_str().unwrap()), "{error}");
    // The system gives this reason for a path that is not free.
    assert!(error.to_lowercase().contains("file exists"), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), original);
}

#[test]
fn invalid_surface_geometry_fails_before_output_creation() {
    use neuroimg::gifti::{self, Surface};
    let path = create_kept_output_dir().join("invalid.surf.gii");
    let vertices = vec![[0.0, 1.0, 2.0], [3.0, 4.0, 5.0], [6.0, 7.0, 8.0]];
    let triangles = vec![[0, 1, 2]];
    let mut infinite = vertices.clone();
    infinite[1][2] = f32::INFINITY;
    let empty = "at least one vertex and one triangle";
    for (new_vertices, new_triangles, expected) in [
        (vec![], triangles.clone(), empty),
        (vertices.clone(), vec![], empty),
        (infinite, triangles.clone(), "not finite"),
        (
            vertices.clone(),
            vec![[0, 1, 3]],
            "is not below the vertex count",
        ),
    ] {
        let mut surface = Surface::new(vertices.clone(), triangles.clone()).unwrap();
        surface.vertices.clone_from(&new_vertices);
        surface.triangles.clone_from(&new_triangles);
        for result in [
            gifti::write(&path, &surface),
            Surface::new(new_vertices, new_triangles).map(drop),
        ] {
            let error = result.unwrap_err().to_string();
            assert!(error.contains(expected), "{expected}: {error}");
        }
        assert!(!path.exists());
    }
}

#[test]
fn inline_gifti_arrays_ignore_external_file_metadata() {
    let root = create_kept_output_dir();
    let path = root.join("inline.surf.gii");
    std::fs::write(&path, r#"<?xml version="1.0"?>
<GIFTI Version="1.0" NumberOfDataArrays="1">
<DataArray Intent="NIFTI_INTENT_TRIANGLE" DataType="NIFTI_TYPE_INT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="1" Dim1="3" Encoding="GZipBase64Binary" Endian="LittleEndian" ExternalFileName="unused.raw" ExternalFileOffset="0"><Data>eJxjYGBgYARiJiAGAAAcAAQ=</Data></DataArray>
</GIFTI>"#).unwrap();
    assert_eq!(
        neuroimg::gifti::read_triangles(&path).unwrap(),
        vec![[0, 1, 2]]
    );
}

#[test]
fn external_gifti_binary_arrays_are_rejected() {
    let path = create_kept_output_dir().join("external.surf.gii");
    std::fs::write(&path, r#"<?xml version="1.0"?>
<GIFTI Version="1.0" NumberOfDataArrays="1">
<DataArray Intent="NIFTI_INTENT_TRIANGLE" DataType="NIFTI_TYPE_INT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="1" Dim1="3" Encoding="ExternalFileBinary" Endian="LittleEndian" ExternalFileName="../outside.raw" ExternalFileOffset="0"><Data/></DataArray>
</GIFTI>"#).unwrap();
    let error = neuroimg::gifti::read_triangles(&path).unwrap_err();
    assert!(error.to_string().contains("External GIFTI binary arrays"));
}

#[test]
fn a_scalar_map_takes_the_given_name() {
    let dir = tempfile::tempdir().unwrap().keep();
    let one_vertex = Specification {
        brain_models: vec![BrainModelSpecification::Surface {
            structure: "CIFTI_STRUCTURE_CORTEX_LEFT".into(),
            vertices: vec![0],
            vertex_count: 1,
        }],
        maps: Maps::Scalars {
            names: vec!["thickness".into()],
        },
        volume_affine: None,
        volume_shape: None,
    };
    let image = DenseCifti::create(dir.join("source.dscalar.nii"), &one_vertex, &[3.0]).unwrap();
    let out = dir.join("named.dscalar.nii");
    image
        .write_scalar_map(&out, "network labels", &[0.0])
        .unwrap();
    let written = DenseCifti::open(&out).unwrap();
    assert_eq!(written.maps().names(), ["network labels"]);
    assert_eq!(written.read_column(0).unwrap(), [0.0]);
}

#[test]
fn typed_voxels_keep_stored_bits_and_reject_a_different_type() {
    macro_rules! check {
        ($value:expr, $kind:ident, $number:ty) => {{
            let value = $value;
            let mut image = Volume::from_voxels(vec![1], vec![1.], &[value]).unwrap();
            assert_eq!(image.voxel_type, VoxelType::$kind);
            assert_eq!(image.data, value.to_le_bytes());
            image.scale = Some(Scale {
                slope: 2.,
                intercept: 1.,
            });
            assert_eq!(image.stored_voxels::<$number>().unwrap(), [value]);
        }};
    }
    check!(i8::MIN, I8, i8);
    check!(u8::MAX, U8, u8);
    check!(i16::MIN, I16, i16);
    check!(u16::MAX, U16, u16);
    check!(i32::MIN, I32, i32);
    check!(u32::MAX, U32, u32);
    check!(i64::MIN, I64, i64);
    check!(u64::MAX, U64, u64);
    check!(-0.5f32, F32, f32);
    check!(f64::MAX, F64, f64);

    let mut image = Volume::from_voxels(vec![1], vec![1.], &[u64::MAX]).unwrap();
    assert!(matches!(
        image.stored_voxels::<i64>(),
        Err(neuroimg::VolumeError::TypeMismatch {
            stored: VoxelType::U64,
            requested: VoxelType::I64,
        })
    ));
    image.data.pop();
    assert!(image.stored_voxels::<u64>().is_err());
    assert!(Volume::from_voxels(vec![2], vec![1.], &[1u8]).is_err());
    assert!(Volume::from_voxels(vec![0], vec![1.], &[] as &[u8]).is_err());
}

#[test]
fn failed_nifti_writes_leave_no_file() {
    let root = create_kept_output_dir();
    let mut source = sample_volume();
    source.dims = vec![40_000, 1, 1];
    source.data = vec![0; 80_000];
    for name in ["long-axis.nii", "long-axis.nii.gz"] {
        let path = root.join(name);
        // A NIfTI-1 header stores each dimension in 16 bits.
        assert!(nifti::write(&path, &source, Version::One).is_err());
        assert!(!path.exists(), "{name} remains after the failed write");
        nifti::write(&path, &source, Version::Two).unwrap();
        assert_eq!(neuroimg::read(&path).unwrap().data, source.data);
    }
}

#[test]
fn mgh_repetition_time_is_read_and_written_in_seconds() {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("test_data/vendor/volume/nibabel/test.mgz");
    let source = neuroimg::read(&source).unwrap();
    // Massachusetts General Hospital (MGH) files store the repetition time in milliseconds.
    let stored = ("TR".to_owned(), "2".to_owned());
    assert!(source.header.fields.contains(&stored));
    assert_eq!(source.spacing[3], 0.002);
    let path = create_kept_output_dir().join("repetition-time.nii");
    nifti::write(&path, &source, Version::Two).unwrap();
    let written = neuroimg::read(&path).unwrap();
    assert_eq!(written.spacing[..3], source.spacing[..3]);
    assert_eq!(written.spacing[3], 0.002);
    let (_, units) = written
        .header
        .fields
        .iter()
        .find(|(name, _)| name == "xyzt_units")
        .unwrap();
    assert!(units.contains("time: seconds"), "{units}");
}

#[test]
fn gifti_triangles_beyond_the_pointset_are_rejected() {
    let path = create_kept_output_dir().join("outside.surf.gii");
    std::fs::write(&path, r#"<?xml version="1.0"?>
<GIFTI Version="1.0" NumberOfDataArrays="2">
<DataArray Intent="NIFTI_INTENT_POINTSET" DataType="NIFTI_TYPE_FLOAT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="3" Dim1="3" Encoding="ASCII" Endian="LittleEndian" ExternalFileName="" ExternalFileOffset=""><Data>0 0 0 1 0 0 0 1 0</Data></DataArray>
<DataArray Intent="NIFTI_INTENT_TRIANGLE" DataType="NIFTI_TYPE_INT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="1" Dim1="3" Encoding="ASCII" Endian="LittleEndian" ExternalFileName="" ExternalFileOffset=""><Data>0 1 3</Data></DataArray>
</GIFTI>"#).unwrap();
    let error = neuroimg::gifti::read_triangles(&path).unwrap_err();
    assert!(
        error.to_string().contains("exceeds the pointset"),
        "{error}"
    );
}

#[test]
fn nifti_time_spacing_is_converted_to_seconds() {
    let root = create_kept_output_dir();
    let mut source = sample_volume();
    source.dims = vec![2, 2, 1, 2];
    // Byte 123 is `xyzt_units` (nifti1.h). Its low three bits hold the length unit, and 2 means
    // millimeters.
    for (name, time_code, stored) in [
        ("seconds", 8, 1.5),
        ("milliseconds", 16, 1_500.),
        ("microseconds", 24, 1_500_000.),
    ] {
        source.spacing = vec![2., 3., 4., stored];
        let path = root.join(format!("{name}.nii"));
        nifti::write(&path, &source, Version::One).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[123] = 2 | time_code;
        std::fs::write(&path, bytes).unwrap();
        let read = neuroimg::read(&path).unwrap();
        assert_eq!(read.spacing, [2., 3., 4., 1.5], "{name}");
        let copy = root.join(format!("{name}-copy.nii"));
        nifti::write(&copy, &read, Version::One).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap()[123], 2 | 8, "{name}");
        assert_eq!(neuroimg::read(&copy).unwrap().spacing, read.spacing);
    }
}

#[cfg(windows)]
#[test]
fn failed_gifti_writes_retain_the_partial_file() {
    // Windows file locks block writes through other handles, which forces a write failure.
    // Locks on other systems do not block them, so no test forces the failure there.
    use neuroimg::gifti::{self, Surface};
    let folder = create_kept_output_dir();
    let vertices = (0..1_000_000u32)
        .map(|n| [n, n ^ 0x5555, n.wrapping_mul(2_654_435_761)].map(|value| value as f32))
        .collect();
    let surface = Surface::new(vertices, vec![[0, 1, 2]]).unwrap();
    // A write can end before the other thread locks the file. The next attempt uses a new name.
    for attempt in 0..10 {
        let path = folder.join(format!("locked{attempt}.surf.gii"));
        let locked = path.clone();
        let locker = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while std::time::Instant::now() < deadline {
                if let Ok(file) = std::fs::File::open(&locked) {
                    file.lock().unwrap();
                    return Some(file);
                }
            }
            None
        });
        let result = gifti::write(&path, &surface);
        let lock = locker.join().unwrap();
        assert!(lock.is_some(), "the writer never created the file");
        drop(lock);
        if result.is_err() {
            assert!(path.is_file());
            let partial = std::fs::read(&path).unwrap();
            assert!(gifti::write(&path, &surface).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), partial);
            return;
        }
    }
    panic!("every write ended before the file was locked");
}

#[test]
fn nifti_lengths_are_converted_to_millimeters() {
    let root = create_kept_output_dir();
    let source = sample_volume();
    let from_meters: fn(f64) -> f64 = |value| value * 1000.;
    let from_micrometers: fn(f64) -> f64 = |value| value / 1000.;
    for (name, length_code, convert) in [
        ("meters", 1, from_meters),
        ("micrometers", 3, from_micrometers),
    ] {
        let path = root.join(format!("{name}.nii"));
        nifti::write(&path, &source, Version::One).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[123] = length_code | 8; // `xyzt_units` in nifti1.h
        std::fs::write(&path, &bytes).unwrap();
        let sform = neuroimg::read(&path).unwrap();
        let mut expected = source.geometry.affine.unwrap();
        for value in expected[..3].iter_mut().flatten() {
            *value = convert(*value);
        }
        let spacing = [2., 3., 4.].map(convert);
        assert_eq!(sform.spacing, spacing, "{name}");
        assert_eq!(sform.geometry.affine, Some(expected), "{name}");
        assert_eq!(sform.geometry.origin, [-10., -20., -30.].map(convert));

        // Select the qform, whose zero quaternion means no rotation.
        // The offsets are from nifti1.h: `qform_code`, `sform_code` and `qoffset_x` to `qoffset_z`.
        bytes[252..256].copy_from_slice(&[1, 0, 0, 0]);
        for (offset, position) in [(268, -10f32), (272, -20.), (276, -30.)] {
            bytes[offset..offset + 4].copy_from_slice(&position.to_le_bytes());
        }
        let path = root.join(format!("{name}-qform.nii"));
        std::fs::write(&path, &bytes).unwrap();
        let qform = neuroimg::read(&path).unwrap();
        assert_eq!(qform.geometry.affine, Some(expected), "{name} qform");

        let copy = root.join(format!("{name}-copy.nii"));
        nifti::write(&copy, &sform, Version::Two).unwrap();
        let copy = neuroimg::read(&copy).unwrap();
        assert_eq!(copy.spacing, sform.spacing, "{name} copy");
        assert_eq!(copy.geometry.affine, sform.geometry.affine, "{name} copy");
    }
}

#[test]
fn nifti_two_rotation_and_offset_are_read_from_the_qform() {
    let folder = create_kept_output_dir();
    let path = folder.join("sform.nii");
    nifti::write(&path, &sample_volume(), Version::Two).unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    // The offsets are from nifti2.h: `pixdim[0]`, `qform_code`, `sform_code`, `quatern_b` and
    // `qoffset_x`.
    bytes[104..112].copy_from_slice(&1f64.to_le_bytes());
    bytes[344..348].copy_from_slice(&1i32.to_le_bytes());
    bytes[348..352].copy_from_slice(&0i32.to_le_bytes());
    // Half a turn around z has the quaternion (0, 0, 0, 1).
    for (index, value) in [0f64, 0., 1., 10., 20., 30.].into_iter().enumerate() {
        bytes[352 + index * 8..360 + index * 8].copy_from_slice(&value.to_le_bytes());
    }
    let path = folder.join("qform.nii");
    std::fs::write(&path, bytes).unwrap();
    let volume = neuroimg::read(&path).unwrap();
    assert_eq!(
        volume.geometry.affine.unwrap(),
        [
            [-2., 0., 0., 10.],
            [0., -3., 0., 20.],
            [0., 0., 4., 30.],
            [0., 0., 0., 1.],
        ]
    );
}

/// Returns the text of a NIfTI header field.
fn header_field<'a>(volume: &'a Volume, field: &str) -> &'a str {
    let mut fields = volume.header.fields.iter();
    &fields.find(|(name, _)| name == field).unwrap().1
}

#[test]
fn nifti_copies_keep_the_reference_of_their_space() {
    let folder = create_kept_output_dir();
    // The offsets of `qform_code` and `sform_code` are from nifti1.h and nifti2.h.
    for (version, qform, sform) in [(Version::One, 252, 254), (Version::Two, 344, 348)] {
        let source = folder.join(format!("{version:?}.nii"));
        nifti::write(&source, &sample_volume(), version).unwrap();
        // `nifti::write` gives a volume without a reference the scanner code 1.
        let written = neuroimg::read(&source).unwrap();
        assert_eq!(written.geometry.reference, Some(ReferenceSpace::Scanner));
        let original = std::fs::read(&source).unwrap();
        for (code, name, reference) in [
            (1, "1 (scanner anatomical)", ReferenceSpace::Scanner),
            (2, "2 (aligned anatomical)", ReferenceSpace::Aligned),
            (3, "3 (Talairach)", ReferenceSpace::Talairach),
            (4, "4 (MNI 152)", ReferenceSpace::Mni152),
            (5, "5 (other template)", ReferenceSpace::OtherTemplate),
        ] {
            // The qform counts only in a file without an sform.
            for (stated, other, other_code) in [(sform, qform, 1), (qform, sform, 0)] {
                let mut bytes = original.clone();
                // The codes are little-endian and below 256, so the first byte holds each of them.
                bytes[stated] = code;
                bytes[other] = other_code;
                let path = folder.join(format!("{version:?}-{stated}-{code}.nii"));
                std::fs::write(&path, bytes).unwrap();
                let volume = neuroimg::read(&path).unwrap();
                assert_eq!(volume.geometry.reference, Some(reference));
                let path = folder.join(format!("{version:?}-{stated}-{code}-copy.nii.gz"));
                nifti::write(&path, &volume, version).unwrap();
                let copy = neuroimg::read(&path).unwrap();
                assert_eq!(
                    header_field(&copy, "sform_code"),
                    name,
                    "{version:?} {stated}"
                );
                assert_eq!(copy.geometry.affine, volume.geometry.affine);
            }
        }
    }
}

#[test]
fn uppercase_gzip_extensions_are_compressed() {
    let path = create_kept_output_dir().join("SCAN.NII.GZ");
    nifti::write(&path, &sample_volume(), Version::One).unwrap();
    assert_eq!(std::fs::read(&path).unwrap()[..2], [0x1f, 0x8b]);
    assert_eq!(neuroimg::read(&path).unwrap().data, sample_volume().data);
}

/// Writes a one-triangle GIFTI file from the encoding and text of its pointset and the text of its matrix.
fn write_gifti_text(name: &str, encoding: &str, data: &str, matrix: &str) -> PathBuf {
    let path = create_kept_output_dir().join(name);
    let text = format!(
        r#"<?xml version="1.0"?>
<GIFTI Version="1.0" NumberOfDataArrays="2">
<DataArray Intent="NIFTI_INTENT_POINTSET" DataType="NIFTI_TYPE_FLOAT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="3" Dim1="3" Encoding="{encoding}" Endian="LittleEndian" ExternalFileName="" ExternalFileOffset="">
<CoordinateSystemTransformMatrix><DataSpace>NIFTI_XFORM_UNKNOWN</DataSpace><TransformedSpace>NIFTI_XFORM_UNKNOWN</TransformedSpace><MatrixData>{matrix}</MatrixData></CoordinateSystemTransformMatrix>
<Data>{data}</Data></DataArray>
<DataArray Intent="NIFTI_INTENT_TRIANGLE" DataType="NIFTI_TYPE_INT32" ArrayIndexingOrder="RowMajorOrder" Dimensionality="2" Dim0="1" Dim1="3" Encoding="ASCII" Endian="LittleEndian" ExternalFileName="" ExternalFileOffset=""><Data>0 1 2</Data></DataArray>
</GIFTI>"#
    );
    std::fs::write(&path, text).unwrap();
    path
}

const IDENTITY: &str = "1 0 0 0\n0 1 0 0\n0 0 1 0\n0 0 0 1\n";
/// The float32 values 0 to 8, little-endian.
const BASE64_POINTS: &str = "AAAAAAAAgD8AAABAAABAQAAAgEAAAKBAAADAQAAA4EAAAABB";
/// The bytes that [`BASE64_POINTS`] encodes, compressed by zlib and encoded as Base64.
const ZLIB_POINTS: &str = "eJxjYACBBnsg4QBEQNwAxAuA+AAQPwBiBkcAUQgFgQ==";

#[test]
fn intact_gifti_data_is_read_in_every_encoding() {
    use neuroimg::gifti;
    let points = vec![[0., 1., 2.], [3., 4., 5.], [6., 7., 8.]];
    for (name, encoding, data) in [
        ("ascii", "ASCII", "0 1 2\n3 4 5\n6 7 8".to_string()),
        ("spaced", "ASCII", "\n  0 1e0 2.0\n\n3 4 5 6 7 8\n".into()),
        (
            "indented",
            "ASCII",
            format!("0{}1 2 3 4 5 6 7 8", " ".repeat(2046)),
        ),
        ("comment", "ASCII", "0 1 2 3 4<!-- --> 5 6 7 8".into()),
        ("section", "ASCII", "<![CDATA[0 1 2 3 4 5 6 7 8]]>".into()),
        ("base64", "Base64Binary", BASE64_POINTS.into()),
        ("gzip", "GZipBase64Binary", ZLIB_POINTS.into()),
    ] {
        let path = write_gifti_text(&format!("{name}.surf.gii"), encoding, &data, IDENTITY);
        assert_eq!(gifti::read(&path).unwrap().vertices, points, "{name}");
    }
    for (name, order, endian, encoding, data, triangles) in [
        (
            "columns",
            "ColumnMajorOrder",
            "LittleEndian",
            "ASCII",
            "0 3 6 1 4 7 2 5 8",
            "0 2 1 1 2 0",
        ),
        (
            "big_endian",
            "RowMajorOrder",
            "BigEndian",
            "Base64Binary",
            "AAAAAD+AAABAAAAAQEAAAECAAABAoAAAQMAAAEDgAABBAAAA",
            "AAAAAAAAAAEAAAACAAAAAgAAAAEAAAAA",
        ),
        (
            "big_endian_columns",
            "ColumnMajorOrder",
            "BigEndian",
            "GZipBase64Binary",
            "eJxjYGBgcHAA4gMMDPYNQBqEHwAxSHwBA4MjkAYAZpAFgQ==",
            "eJxjYAADJiBmhGIQmwEAAFoABw==",
        ),
    ] {
        let path = write_gifti_text(&format!("{name}.surf.gii"), "ASCII", data, IDENTITY);
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("RowMajorOrder", order)
            .replace("LittleEndian", endian)
            .replace("ASCII", encoding)
            .replace("Dim0=\"1\"", "Dim0=\"2\"")
            .replace(">0 1 2<", &format!(">{triangles}<"));
        std::fs::write(&path, text).unwrap();
        let surface = gifti::read(&path).unwrap();
        assert_eq!(surface.vertices, points, "{name}");
        assert_eq!(surface.triangles, [[0, 1, 2], [2, 1, 0]], "{name}");
    }
    // White space can split Base64 text at any character.
    for (encoding, text) in [
        ("Base64Binary", BASE64_POINTS),
        ("GZipBase64Binary", ZLIB_POINTS),
    ] {
        for width in 1..text.len() {
            let lines: Vec<&str> = text
                .as_bytes()
                .chunks(width)
                .map(|line| std::str::from_utf8(line).unwrap())
                .collect();
            let data = format!("\n  {}\n", lines.join("\n  "));
            let path = write_gifti_text("lines.surf.gii", encoding, &data, IDENTITY);
            let vertices = gifti::read(&path).unwrap().vertices;
            assert_eq!(vertices, points, "{encoding} {width}");
        }
    }
}

#[test]
fn damaged_gifti_data_is_rejected() {
    use neuroimg::gifti;
    for (name, encoding, data) in [
        ("cut", "ASCII", "0 1 2 3 4 5 6 7".to_string()),
        ("long", "ASCII", "0 1 2 0 1 2 3 4 5 6 7 8".into()),
        ("lines", "ASCII", "0 1 2\n0 1 2\n3 4 5\n6 7 8\n".into()),
        ("word", "ASCII", "0 1 2 3 x 5 6 7 8".into()),
        ("joined", "ASCII", "0 1 2 3 4.5.5 6 7 8 9".into()),
        ("hexadecimal", "ASCII", "0 0x1 2 3 4 5 6 7 8".into()),
        ("comment", "ASCII", "0 1 2 3 4.5<!-- -->.5\n5 6 7 8".into()),
        ("empty", "ASCII", String::new()),
        ("cut", "Base64Binary", BASE64_POINTS[..40].into()),
        ("long", "Base64Binary", format!("AAAA{BASE64_POINTS}")),
        ("lines", "Base64Binary", format!("{BASE64_POINTS}\nAAAA")),
        ("char", "Base64Binary", BASE64_POINTS.replacen('g', "?", 1)),
        (
            "padded",
            "Base64Binary",
            format!("{}A==", &BASE64_POINTS[..45]),
        ),
        ("zero", "Base64Binary", BASE64_POINTS.replacen('g', "=", 1)),
        ("cut", "GZipBase64Binary", ZLIB_POINTS[..24].into()),
        (
            "char",
            "GZipBase64Binary",
            ZLIB_POINTS.replacen('Y', "?", 1),
        ),
        (
            "changed",
            "GZipBase64Binary",
            ZLIB_POINTS.replacen("uA+", "uB+", 1),
        ),
    ] {
        let file = format!("{name}_{encoding}.surf.gii");
        let path = write_gifti_text(&file, encoding, &data, IDENTITY);
        let result = gifti::read(&path);
        assert!(result.is_err(), "{file}: {result:?}");
        // The triangles are intact, and a damaged array that is not read does not matter.
        assert_eq!(gifti::read_triangles(&path).unwrap(), [[0, 1, 2]], "{file}");
    }
    for (name, matrix) in [
        ("cut", "1 0 0 0 0 1 0 0"),
        ("long", "9 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1"),
    ] {
        let file = format!("{name}_matrix.surf.gii");
        let result = gifti::read(write_gifti_text(
            &file,
            "ASCII",
            "0 1 2 3 4 5 6 7 8",
            matrix,
        ));
        assert!(result.is_err(), "{file}: {result:?}");
    }
}

#[test]
fn large_gifti_text_is_read_at_every_buffer_position() {
    use neuroimg::gifti;
    let count = 3000;
    let numbers: Vec<String> = (0..count * 3).map(|i| format!("-{}5e-1", i % 10)).collect();
    let expected: Vec<f32> = (0..count * 3).map(|i| -((i % 10) as f32) - 0.5).collect();
    let path = write_gifti_text("small.surf.gii", "ASCII", "NUMBERS", IDENTITY);
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("Dim0=\"3\"", &format!("Dim0=\"{count}\""))
        .replace("NUMBERS", &numbers.join("\n"));
    // Each number takes seven characters. The padding moves the end of the read buffer over them.
    for padding in 0..7 {
        let path = path.with_file_name(format!("large{padding}.surf.gii"));
        let start = format!("<!--{}-->\n<GIFTI", "x".repeat(padding));
        std::fs::write(&path, text.replace("<GIFTI", &start)).unwrap();
        let surface = gifti::read(&path).unwrap();
        assert_eq!(surface.vertices.as_flattened(), expected, "{padding}");
    }
}

#[test]
fn gifti_entities_and_early_data_are_read() {
    use neuroimg::gifti;
    let points = [[0., 1., 2.], [3., 4., 5.], [6., 7., 8.]];
    let path = write_gifti_text("gzip.surf.gii", "GZipBase64Binary", ZLIB_POINTS, IDENTITY);
    let gzip = std::fs::read_to_string(&path).unwrap();
    let ascii = gzip
        .replace("GZipBase64Binary", "ASCII")
        .replace(ZLIB_POINTS, "0 1 2 3 4 5 6 7 8");
    let data = format!("<Data>{ZLIB_POINTS}</Data>");
    let system = "<CoordinateSystemTransformMatrix>";
    for (name, text) in [
        (
            "data_first",
            gzip.replacen(&data, "", 1)
                .replacen(system, &format!("{data}{system}"), 1),
        ),
        (
            "entity",
            ascii
                .replacen(
                    "<GIFTI",
                    "<!DOCTYPE GIFTI [<!ENTITY five \"5\">]>\n<GIFTI",
                    1,
                )
                .replacen("4 5 6", "4 &five; 6", 1),
        ),
    ] {
        println!("{name}");
        let path = path.with_file_name(format!("{name}.surf.gii"));
        std::fs::write(&path, text).unwrap();
        let surface = gifti::read(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(surface.vertices, points, "{name}");
    }
}

#[test]
fn invalid_gifti_arrays_are_rejected() {
    use neuroimg::gifti;
    let path = write_gifti_text("gzip.surf.gii", "GZipBase64Binary", ZLIB_POINTS, IDENTITY);
    let gzip = std::fs::read_to_string(&path).unwrap();
    let ascii = gzip
        .replace("GZipBase64Binary", "ASCII")
        .replace(ZLIB_POINTS, "0 1 2 3 4 5 6 7 8");
    let numbers = "<Data>0 1 2 3 4 5 6 7 8</Data>";
    // The product of these axis lengths is 2 to the power 64, plus 4.
    let huge = r#"<DataArray Intent="NIFTI_INTENT_NONE" DataType="NIFTI_TYPE_UINT8" ArrayIndexingOrder="ColumnMajorOrder" Dimensionality="3" Dim0="769546" Dim1="494770" Dim2="48448661" Encoding="ASCII" Endian="LittleEndian" ExternalFileName="" ExternalFileOffset=""><Data>0 0 0 0</Data></DataArray></GIFTI>"#;
    let seven_axes = huge
        .replace("=\"3\"", "=\"7\"")
        .replace("769546", "1")
        .replace("494770", "1")
        .replace(
            "Dim2=\"48448661\"",
            r#"Dim2="1" Dim3="1" Dim4="1" Dim5="1""#,
        )
        .replace("0 0 0 0", "0");
    for (name, text) in [
        ("two_data", ascii.replacen(numbers, &numbers.repeat(2), 1)),
        ("three_data", ascii.replacen(numbers, &numbers.repeat(3), 1)),
        ("seven_axes", ascii.replacen("</GIFTI>", &seven_axes, 1)),
        ("endian", gzip.replacen("LittleEndian", "Little", 1)),
        (
            "integer",
            ascii.replacen(">0 1 2</", ">0 1 4294967298</", 1),
        ),
        ("huge", ascii.replacen("</GIFTI>", huge, 1)),
    ] {
        println!("{name}");
        let path = path.with_file_name(format!("{name}.surf.gii"));
        std::fs::write(&path, text).unwrap();
        let result = gifti::read(&path);
        assert!(result.is_err(), "{name}: {result:?}");
        if name == "seven_axes" {
            let error = result.unwrap_err().to_string();
            assert!(error.contains("Dimensionality"), "{error}");
        }
        if name == "integer" {
            assert!(gifti::read_triangles(&path).is_err());
        }
    }
}

#[test]
fn gifti_transforms_without_a_matrix_are_rejected() {
    let path = write_gifti_text("known.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let text = std::fs::read_to_string(&path).unwrap();
    let path = path.with_file_name("missing.surf.gii");
    let matrix = format!("<MatrixData>{IDENTITY}</MatrixData>");
    std::fs::write(&path, text.replacen(&matrix, "", 1)).unwrap();
    assert!(neuroimg::gifti::read(&path).is_err());
}

#[test]
fn gifti_arrays_without_an_index_order_are_rejected() {
    let path = write_gifti_text("known.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let text = std::fs::read_to_string(&path).unwrap();
    let order = r#"ArrayIndexingOrder="RowMajorOrder""#;
    for (name, replacement) in [("missing", ""), ("unknown", r#"ArrayIndexingOrder="Rows""#)] {
        let path = path.with_file_name(format!("{name}.surf.gii"));
        std::fs::write(&path, text.replacen(order, replacement, 1)).unwrap();
        assert!(neuroimg::gifti::read(&path).is_err(), "{name}");
    }
}

#[test]
fn unknown_gifti_elements_are_skipped() {
    let path = write_gifti_text("known.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let text = std::fs::read_to_string(&path).unwrap();
    let expected = neuroimg::gifti::read(&path).unwrap();
    let nested = format!(
        "<X><Data>{}{}</Data></X>",
        "<X>".repeat(20),
        "</X>".repeat(20)
    );
    for (name, element) in [
        ("unknown", "<Unknown><Data>9 9</Data></Unknown>"),
        ("nested", nested.as_str()),
    ] {
        let path = path.with_file_name(format!("{name}.surf.gii"));
        let start = format!("{element}<DataArray ");
        std::fs::write(&path, text.replacen("<DataArray ", &start, 1)).unwrap();
        assert_eq!(neuroimg::gifti::read(&path).unwrap(), expected, "{name}");
    }
}

#[test]
fn the_last_repeated_gifti_text_element_counts() {
    let path = write_gifti_text("known.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let mut expected = neuroimg::gifti::read(&path).unwrap();
    let metadata = "<MetaData><MD><Name>a</Name><Name>key</Name><Value>b</Value>\
                    <Value>text</Value></MD></MetaData>";
    let mut text = std::fs::read_to_string(&path).unwrap();
    let start = format!("{metadata}<DataArray ");
    text = text.replacen("<DataArray ", &start, 1);
    for element in ["DataSpace", "TransformedSpace"] {
        let first = format!("<{element}>");
        assert!(text.contains(&first), "{element}");
        text = text.replacen(&first, &format!("{first}other</{element}>{first}"), 1);
    }
    std::fs::write(&path, text).unwrap();
    expected.metadata.insert("key".into(), "text".into());
    assert_eq!(neuroimg::gifti::read(&path).unwrap(), expected);
}

#[test]
fn gifti_files_that_cannot_be_parsed_are_rejected() {
    let path = write_gifti_text("known.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let text = std::fs::read_to_string(&path).unwrap();
    let mismatched = text.replacen("<DataArray ", "<DataArrays ", 1);
    for (name, text) in [
        ("missing", None),
        ("words", Some("not an XML document")),
        ("mismatched", Some(mismatched.as_str())),
    ] {
        let path = path.with_file_name(format!("{name}.surf.gii"));
        if let Some(text) = text {
            std::fs::write(&path, text).unwrap();
        }
        let error = neuroimg::gifti::read(&path).unwrap_err().to_string();
        assert!(
            error.contains("The GIFTI file could not be read"),
            "{name}: {error}"
        );
    }
}

#[test]
fn damaged_gifti_data_in_column_order_is_rejected() {
    let path = write_gifti_text("rows.surf.gii", "ASCII", "0 1 2 3", IDENTITY);
    let text = std::fs::read_to_string(&path).unwrap();
    let path = path.with_file_name("columns.surf.gii");
    std::fs::write(&path, text.replace("RowMajor", "ColumnMajor")).unwrap();
    assert!(neuroimg::gifti::read(&path).is_err());
}

#[test]
fn empty_gifti_metadata_is_preserved() {
    use neuroimg::gifti::{self, Surface};
    let mut surface = Surface::new(vec![[0.0, 1.0, 2.0]], vec![[0, 0, 0]]).unwrap();
    surface.metadata.insert("Description".into(), String::new());
    surface.triangle_metadata.insert(String::new(), "x".into());
    let path = create_kept_output_dir().join("empty.surf.gii");
    gifti::write(&path, &surface).unwrap();
    assert_eq!(gifti::read(&path).unwrap(), surface);
}

#[test]
fn gifti_text_in_several_pieces_is_read_whole() {
    use neuroimg::gifti;
    let path = write_gifti_text("known.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let known = std::fs::read_to_string(&path).unwrap();
    let path = path.with_file_name("pieces.surf.gii");
    let read = |name: &str, value: &str, space: &str| {
        let entry = format!(
            "<MetaData><MD><Name>{name}</Name><Value>{value}</Value></MD></MetaData><DataArray"
        );
        let text = known.replacen("<DataArray", &entry, 1).replacen(
            "<DataSpace>NIFTI_XFORM_UNKNOWN</DataSpace>",
            &format!("<DataSpace>{space}</DataSpace>"),
            1,
        );
        assert!(text.contains(space), "{space}");
        std::fs::write(&path, text).unwrap();
        gifti::read(&path).unwrap()
    };
    for (text, expected) in [
        ("<![CDATA[ab]]><![CDATA[cd]]>", "abcd"),
        ("<![CDATA[ab]]>cd", "abcd"),
        ("ab<![CDATA[cd]]>ef", "abcdef"),
        ("<![CDATA[ab]]> <![CDATA[cd]]>", "ab cd"),
        ("<![CDATA[]]><![CDATA[ab]]>", "ab"),
        ("<![CDATA[ab]]><!-- note --><![CDATA[cd]]>", "abcd"),
        ("ab<Unknown>x</Unknown>cd", "abcd"),
        ("<![CDATA[ab]]><Unknown><![CDATA[x]]></Unknown>cd", "abcd"),
        ("<![CDATA[a]]]]><![CDATA[>b]]>", "a]]>b"),
        ("a]]&gt;b", "a]]>b"),
        // White space between the last section and the end of the element is layout.
        ("<![CDATA[ab]]>\n  ", "ab"),
        ("<![CDATA[ab ]]>\n  ", "ab "),
        ("<![CDATA[ab]]><![CDATA[cd]]>\n  ", "abcd"),
        ("<![CDATA[]]>\n  ", ""),
        ("ab ", "ab "),
        // White space before the first section is layout too.
        ("\n  <![CDATA[ab]]>", "ab"),
        ("\n  <![CDATA[ ab]]>\n<![CDATA[cd]]>", " ab\ncd"),
        ("\n  <![CDATA[]]>", ""),
    ] {
        let surface = read(text, text, text);
        let entry = [(expected.to_owned(), expected.to_owned())];
        assert_eq!(surface.metadata, entry.into(), "{text}");
        let space = &surface.coordinate_systems[0].data_space;
        assert_eq!(space, expected, "{text}");
        let copy = create_kept_output_dir().join("copy.surf.gii");
        gifti::write(&copy, &surface).unwrap();
        assert_eq!(gifti::read(&copy).unwrap(), surface, "{text}");
    }
    // A section outside the text does not end it.
    let surface = read("key", "</Value><![CDATA[]]><Value>  ", "x");
    assert_eq!(surface.metadata["key"], "  ");
}

#[test]
fn labels_with_the_same_name_keep_their_keys() {
    let maps = |keys: [i32; 3]| Maps::Labels {
        names: vec!["regions".into()],
        tables: vec![vec![
            label(keys[0], "area", [1., 0., 0., 1.]),
            label(keys[1], "area", [0., 1., 0., 1.]),
            label(keys[2], "", [0., 0., 0., 0.]),
        ]],
    };
    let folder = create_kept_output_dir();
    let specification = dense_specification(maps([-3, 2, 7]));
    let values = [-3., 2., 2., 7., -3.];
    let path = folder.join("same.dlabel.nii");
    DenseCifti::create(&path, &specification, &values).unwrap();
    let image = DenseCifti::open(&path).unwrap();
    assert_eq!(image.maps(), &specification.maps);
    assert_eq!(image.read_column(0).unwrap(), values);

    // CiftiLib reserves this key for a label without a key.
    let path = folder.join("reserved.dlabel.nii");
    let specification = dense_specification(maps([i32::MIN, 2, 7]));
    assert!(DenseCifti::create(&path, &specification, &[2., 2., 2., 7., 7.]).is_err());
    assert!(!path.exists());
}

#[test]
fn nifti_axes_after_the_third_can_lack_a_spacing() {
    let folder = create_kept_output_dir();
    let mut source = sample_volume();
    source.dims = vec![2, 2, 1, 1, 2];
    source.spacing = vec![2., 3., 4., 0., 0.];
    let path = folder.join("vector.nii");
    nifti::write(&path, &source, Version::One).unwrap();
    assert_eq!(neuroimg::read(&path).unwrap().spacing, source.spacing);
    for (axis, spacing) in [(2, 0.), (3, -1.), (4, f64::NAN)] {
        let mut source = source.clone();
        source.spacing[axis] = spacing;
        let path = folder.join("invalid.nii");
        assert!(nifti::write(&path, &source, Version::One).is_err());
    }
}

#[test]
fn nifti_one_rejects_numbers_that_do_not_fit() {
    type Change = fn(&mut Volume);

    let folder = create_kept_output_dir();
    let changes: [(&str, Change); 4] = [
        ("small slope", |volume| {
            volume.scale.as_mut().unwrap().slope = 1e-46;
        }),
        ("large slope", |volume| {
            volume.scale.as_mut().unwrap().slope = 1e39;
        }),
        ("small spacing", |volume| volume.spacing[0] = 1e-50),
        ("large origin", |volume| {
            volume.geometry.affine.as_mut().unwrap()[0][3] = 1e39;
        }),
    ];
    for (name, change) in changes {
        let mut source = sample_volume();
        change(&mut source);
        let path = folder.join(format!("{name}.nii"));
        assert!(
            nifti::write(&path, &source, Version::One).is_err(),
            "{name}"
        );
        nifti::write(&path, &source, Version::Two).unwrap();
        let read = neuroimg::read(&path).unwrap();
        assert_eq!(read.scale, source.scale, "{name}");
        assert_eq!(read.geometry.affine, source.geometry.affine, "{name}");
    }
}

#[test]
fn directions_with_a_time_coordinate_are_written() {
    // The Insight Toolkit (ITK) stores a direction matrix of 4 rows and 4 columns for a series of
    // volumes.
    let folder = create_kept_output_dir();
    let mut source = sample_volume();
    source.dims = vec![2, 2, 1, 2];
    source.spacing = vec![2., 3., 4., 1.5];
    source.geometry.affine = None;
    source.geometry.origin = vec![1., 2., 3., 7.];
    source.geometry.direction = (0..4)
        .map(|axis| (0..4).map(|row| f64::from(u8::from(row == axis))).collect())
        .collect();
    let path = folder.join("series.nii");
    nifti::write(&path, &source, Version::Two).unwrap();
    let read = neuroimg::read(&path).unwrap();
    assert_eq!(read.spacing, source.spacing);
    assert_eq!(
        read.geometry.affine.unwrap(),
        [
            [2., 0., 0., 1.],
            [0., 3., 0., 2.],
            [0., 0., 4., 3.],
            [0., 0., 0., 1.]
        ]
    );
    for (axis, row) in [(0, 3), (3, 0)] {
        let mut source = source.clone();
        source.geometry.direction[axis][row] = 0.1;
        let path = folder.join("mixed.nii");
        assert!(nifti::write(&path, &source, Version::Two).is_err());
    }
}

#[test]
fn a_slice_in_any_plane_is_written() {
    let folder = create_kept_output_dir();
    let mut source = sample_volume();
    source.dims = vec![2, 4];
    source.spacing = vec![2., 3.];
    source.geometry.affine = None;
    for (name, first, second, normal) in [
        ("axial", [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]),
        ("coronal", [1., 0., 0.], [0., 0., 1.], [0., -1., 0.]),
        ("sagittal", [0., 1., 0.], [0., 0., 1.], [1., 0., 0.]),
        ("oblique", [1., 0., 0.], [0., 0.6, 0.8], [0., -0.8, 0.6]),
    ] {
        source.geometry.direction = vec![first.to_vec(), second.to_vec()];
        let path = folder.join(format!("{name}.nii"));
        nifti::write(&path, &source, Version::Two).unwrap();
        let affine = neuroimg::read(&path).unwrap().geometry.affine.unwrap();
        for row in 0..3 {
            let expected = [first[row] * 2., second[row] * 3., normal[row]];
            for (value, expected) in affine[row].iter().zip(expected) {
                assert!((value - expected).abs() < 1e-12, "{name}: {affine:?}");
            }
        }
    }
}

#[test]
fn cifti_names_that_xml_cannot_hold_are_rejected() {
    let folder = create_kept_output_dir();
    for text in ["a\u{1}", "a\u{b}", "a\u{1f}", "a\u{fffe}"] {
        let path = folder.join("invalid.dscalar.nii");
        let maps = Maps::Scalars {
            names: vec![text.into()],
        };
        assert!(DenseCifti::create(&path, &dense_specification(maps), &[0.; 5]).is_err());
        let maps = Maps::Labels {
            names: vec!["regions".into()],
            tables: vec![vec![label(0, text, [0.; 4])]],
        };
        assert!(DenseCifti::create(&path, &dense_specification(maps), &[0.; 5]).is_err());
        assert!(!path.exists(), "{text:?}");
    }
}

#[test]
fn cifti_rejects_unreadable_output_and_retains_created_files() {
    let folder = create_kept_output_dir();
    let series = |start, step| {
        dense_specification(Maps::Series {
            start,
            step,
            count: 1,
        })
    };
    let mut large = series(0., 1.);
    large.volume_affine.as_mut().unwrap()[0][0] = 1e40;
    // The file keeps seven decimals, so the second axis would become parallel to the first.
    let mut small = series(0., 1.);
    small.volume_affine.as_mut().unwrap()[0] = [2., 2., 0., 0.];
    small.volume_affine.as_mut().unwrap()[1] = [0., 1e-9, 0., 0.];
    let path = folder.join("large.dtseries.nii");
    assert!(DenseCifti::create(&path, &large, &[0.; 5]).is_err());
    assert!(!path.exists());
    for (name, specification) in [("small", small), ("time", series(1e308, 1e-6))] {
        let path = folder.join(format!("{name}.dtseries.nii"));
        assert!(DenseCifti::create(&path, &specification, &[0.; 5]).is_err());
        assert!(path.is_file());
        let partial = std::fs::read(&path).unwrap();
        assert!(DenseCifti::create(&path, &series(0., 1.), &[0.; 5]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), partial);
    }
}

#[test]
fn map_writers_reject_a_matrix_that_rounds_to_a_singular_matrix() {
    let folder = create_kept_output_dir();
    let source = folder.join("source.dscalar.nii");
    let spec = dense_specification(Maps::Scalars {
        names: vec!["source".into()],
    });
    DenseCifti::create(&source, &spec, &[0.; 5]).unwrap();
    let bytes = edit_cifti_xml(&std::fs::read(source).unwrap(), |xml| {
        let text = replace_first(xml, "2.0000000 0.0000000 0.0000000 -10.", "2 2 0 -10.");
        replace_first(
            &text,
            "0.0000000 3.0000000 0.0000000 -20.",
            "0 0.000000001 0 -20.",
        )
    });
    let input = folder.join("oblique.dscalar.nii");
    std::fs::write(&input, bytes).unwrap();
    let image = DenseCifti::open(input).unwrap();
    let scalar = folder.join("rounded.dscalar.nii");
    let labels = folder.join("rounded.dlabel.nii");
    let table = [label(0, "unknown", [0.; 4])];
    assert!(image.write_scalar_map(&scalar, "values", &[0.; 5]).is_err());
    assert!(
        image
            .write_label_map(&labels, "regions", &table, &[0.; 5])
            .is_err()
    );
    assert!(scalar.is_file() && labels.is_file());
}

#[test]
fn label_keys_that_a_float_cannot_hold_are_rejected() {
    let folder = create_kept_output_dir();
    let specification = |key| {
        dense_specification(Maps::Labels {
            names: vec!["regions".into()],
            tables: vec![vec![label(key, "area", [1.; 4])]],
        })
    };
    let path = folder.join("even.dlabel.nii");
    DenseCifti::create(&path, &specification(16_777_218), &[16_777_218.; 5]).unwrap();
    let odd = folder.join("odd.dlabel.nii");
    assert!(DenseCifti::create(&odd, &specification(16_777_217), &[16_777_216.; 5]).is_err());
    assert!(!odd.exists());

    let mut bytes = std::fs::read(&path).unwrap();
    let start = bytes
        .windows(8)
        .position(|text| text == b"16777218")
        .expect("label key");
    bytes[start + 7] = b'7';
    std::fs::write(&odd, &bytes).unwrap();
    let error = DenseCifti::open(&odd).unwrap_err().to_string();
    assert!(error.contains("16777217"), "{error}");

    // This key equals 1 in its lowest 32 bits. The label name makes room for the longer number.
    let label = bytes
        .windows(4)
        .position(|text| text == b"area")
        .expect("label name");
    bytes.copy_within(start + 8..label + 2, start + 10);
    bytes[start..start + 10].copy_from_slice(b"4294967297");
    let long = folder.join("long.dlabel.nii");
    std::fs::write(&long, bytes).unwrap();
    let error = DenseCifti::open(&long).unwrap_err().to_string();
    assert!(error.contains("4294967297"), "{error}");
}

#[test]
fn cifti_files_shorter_than_their_stated_size_are_rejected() {
    let folder = create_kept_output_dir();
    let path = folder.join("series.dtseries.nii");
    let maps = Maps::Series {
        start: 0.,
        step: 1.,
        count: 1_000_003,
    };
    DenseCifti::create(&path, &dense_specification(maps), &vec![0.; 5_000_015]).unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.truncate(100_000);
    // The header holds the count as an integer, and the XML holds it as text.
    let count = 9_000_003_i64;
    let field = bytes
        .windows(8)
        .position(|field| field == 1_000_003_i64.to_le_bytes())
        .expect("dimension");
    bytes[field..field + 8].copy_from_slice(&count.to_le_bytes());
    let text = bytes
        .windows(7)
        .position(|text| text == b"1000003")
        .expect("series length");
    bytes[text..text + 7].copy_from_slice(b"9000003");
    let path = folder.join("short.dtseries.nii.gz");
    std::fs::write(&path, gzip(&bytes)).unwrap();
    let error = DenseCifti::open(&path).unwrap_err().to_string();
    assert!(error.contains("truncated"), "{error}");
}

#[test]
fn cifti_offsets_far_beyond_the_file_are_rejected() {
    let folder = create_kept_output_dir();
    let series = std::fs::read(nibabel_files().0.join("series.dtseries.nii")).unwrap();

    // The offsets are from nifti2.h: `dim[5]` and `vox_offset`. The first extension starts at byte
    // 544 with its size.
    let mut extension = series.clone();
    extension[168..176].copy_from_slice(&(1_i64 << 40).to_le_bytes());
    extension[544..548].copy_from_slice(&2_147_483_632_i32.to_le_bytes());

    // The sum of this offset and the size of the matrix does not fit in 64 bits.
    let points = 1_i64 << 50;
    let mut offset = edit_cifti_xml(&series, |xml| {
        let count = format!("NumberOfSeriesPoints=\"{points}\"");
        replace_first(xml, "NumberOfSeriesPoints=\"3\"", &count)
    });
    // Eight zero bytes replace the 21 values. An extension size of 0 ends the list of extensions.
    offset.truncate(offset.len() - 21 * 4);
    offset.extend([0; 8]);
    offset[56..64].copy_from_slice(&points.to_le_bytes());
    offset[168..176].copy_from_slice(&i64::MAX.to_le_bytes());

    for (name, bytes) in [("extension", extension), ("offset", offset)] {
        let path = folder.join(format!("{name}.dtseries.nii"));
        std::fs::write(&path, bytes).unwrap();
        let error = DenseCifti::open(&path).unwrap_err().to_string();
        assert!(error.contains("truncated"), "{name}: {error}");
    }
}

#[test]
fn cifti_numbers_out_of_range_are_rejected() {
    let folder = create_kept_output_dir();
    let reference = nibabel_files().0;
    let one = std::fs::read(reference.join("cifti1_milliseconds.dtseries.nii")).unwrap();
    let two = std::fs::read(reference.join("series.dtseries.nii")).unwrap();
    let dimension = "AppliesToMatrixDimension";
    // The last two dimension lists need 32 gigabytes of memory unless the reader checks them first.
    for (index, (file, attribute, from, to, expected)) in [
        (&two, "SeriesExponent", "0", "400", "not finite"),
        (&two, "MeterExponent", "-3", "40", "not finite"),
        (&two, "SeriesExponent", "0", "4294967296", "out of range"),
        (&two, "MeterExponent", "-3", "4294967293", "out of range"),
        (&two, "CIFTI Version", "2.0", "65538", "out of range"),
        (&two, dimension, "0", "4294967296", "out of range"),
        (&two, dimension, "0", "0,3", "out of range"),
        (&two, dimension, "0", "0,2000000000", "out of range"),
        (&one, dimension, "1", "1,2000000000", "out of range"),
    ]
    .into_iter()
    .enumerate()
    {
        let bytes = edit_cifti_xml(file, |xml| {
            let from = format!("{attribute}=\"{from}\"");
            replace_first(xml, &from, &format!("{attribute}=\"{to}\""))
        });
        let path = folder.join(format!("{index}.dtseries.nii"));
        std::fs::write(&path, bytes).unwrap();
        let error = DenseCifti::open(&path).unwrap_err().to_string();
        assert!(error.contains(expected), "{attribute} {to}: {error}");
    }
}

#[test]
fn cifti_surface_sizes_do_not_affect_memory_use() {
    let folder = create_kept_output_dir();
    let series = std::fs::read(nibabel_files().0.join("series.dtseries.nii")).unwrap();
    // One table entry per vertex would need seven petabytes.
    let size = 1_000_000_000_000_000;
    let bytes = edit_cifti_xml(&series, |xml| {
        let size = format!("SurfaceNumberOfVertices=\"{size}\"");
        replace_first(xml, "SurfaceNumberOfVertices=\"7\"", &size)
    });
    let path = folder.join("size.dtseries.nii");
    std::fs::write(&path, bytes).unwrap();
    let image = DenseCifti::open(&path).unwrap();
    let left = "CIFTI_STRUCTURE_CORTEX_LEFT";
    assert_eq!(image.geometry().vertex_counts[left], size);
    assert_eq!(image.read_rows(3, 1).unwrap(), [-0.25, 8.5, 17.25]);
}

#[test]
fn cifti_files_with_other_axes_are_rejected() {
    let folder = create_kept_output_dir();
    let reference = nibabel_files().0;
    let series = std::fs::read(reference.join("series.dtseries.nii")).unwrap();
    let scalars = std::fs::read(reference.join("scalars.dscalar.nii")).unwrap();

    let hertz = edit_cifti_xml(&series, |xml| replace_first(xml, "SECOND", "HERTZ"));
    // Seven parcels of one vertex each replace the brain models of the seven rows.
    let parcels = edit_cifti_xml(&scalars, |xml| {
        let (start, _) = xml.rsplit_once("<MatrixIndicesMap ").unwrap();
        let parcels: String = (0..7)
            .map(|vertex| {
                format!(
                    "<Parcel Name=\"p{vertex}\">\
                     <Vertices BrainStructure=\"CIFTI_STRUCTURE_CORTEX_LEFT\">{vertex}</Vertices>\
                     </Parcel>"
                )
            })
            .collect();
        format!(
            "{start}<MatrixIndicesMap AppliesToMatrixDimension=\"1\" \
             IndicesMapToDataType=\"CIFTI_INDEX_TYPE_PARCELS\">\
             <Surface BrainStructure=\"CIFTI_STRUCTURE_CORTEX_LEFT\" \
             SurfaceNumberOfVertices=\"7\"/>{parcels}</MatrixIndicesMap></Matrix></CIFTI>"
        )
    });
    // The brain models describe the rows and the columns. `dim[5]` is at byte 56 (nifti2.h), and
    // the matrix grows from 7 x 2 to 7 x 7 values.
    let mut connectivity = edit_cifti_xml(&scalars, |xml| {
        let (start, models) = xml.rsplit_once("<MatrixIndicesMap ").unwrap();
        let (start, _) = start.split_once("<MatrixIndicesMap ").unwrap();
        let models = replace_first(models, "Dimension=\"1\"", "Dimension=\"0,1\"");
        format!("{start}<MatrixIndicesMap {models}")
    });
    connectivity[56..64].copy_from_slice(&7_i64.to_le_bytes());
    connectivity.extend([0; 7 * 5 * 4]);

    for (name, bytes, expected) in [
        ("hertz.dtseries.nii", hertz, "seconds"),
        ("parcels.pscalar.nii", parcels, "dense two-dimensional"),
        (
            "matrix.dconn.nii",
            connectivity,
            "series, scalar or label maps",
        ),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        let error = DenseCifti::open(&path).unwrap_err().to_string();
        assert!(error.contains(expected), "{name}: {error}");
    }
}

#[test]
fn compressed_gifti_files_are_read() {
    use neuroimg::gifti;

    let path = write_gifti_text("plain.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let surface = gifti::read(&path).unwrap();
    let mut bytes = gzip(&std::fs::read(&path).unwrap());
    let path = path.with_file_name("compressed.surf.gii.gz");
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(gifti::read(&path).unwrap(), surface);
    assert_eq!(gifti::read_triangles(&path).unwrap(), surface.triangles);

    // The last 8 bytes hold the checksum and the length.
    let checksum = bytes.len() - 8;
    std::fs::write(&path, &bytes[..checksum]).unwrap();
    assert!(gifti::read(&path).is_err());
    bytes[checksum] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    assert!(gifti::read(&path).is_err());

    let output = path.with_file_name("output.surf.gii.gz");
    assert!(gifti::write(&output, &surface).is_err());
    assert!(!output.exists());
}

#[test]
fn gifti_line_breaks_are_stored_once() {
    use neuroimg::gifti;
    let path = write_gifti_text("known.surf.gii", "ASCII", "0 1 2 3 4 5 6 7 8", IDENTITY);
    let mut surface = gifti::read(&path).unwrap();
    surface.metadata.insert("key".into(), "one\r\ntwo".into());
    let path = path.with_file_name("breaks.surf.gii");
    gifti::write(&path, &surface).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.windows(8).any(|text| text == b"one\r\ntwo"));
    assert!(!bytes.windows(3).any(|text| text == b"\r\r\n"));
    assert_eq!(gifti::read(&path).unwrap().metadata["key"], "one\ntwo");
}

#[cfg(windows)]
#[test]
fn gifti_numbers_do_not_depend_on_the_locale() {
    // Windows always has the German locale, which writes a comma before the decimals.
    use neuroimg::gifti;
    use std::ffi::{CStr, c_char, c_int};
    unsafe extern "C" {
        fn setlocale(category: c_int, locale: *const c_char) -> *const c_char;
        fn _configthreadlocale(mode: c_int) -> c_int;
    }
    const LC_ALL: c_int = 0;
    const ENABLE_PER_THREAD_LOCALE: c_int = 1;

    let matrix = IDENTITY.replacen('1', "0.5", 1);
    let path = write_gifti_text("point.surf.gii", "ASCII", "0 1.5 2 3 4 5 6 7 8", &matrix);
    let expected = gifti::read(&path).unwrap();
    assert_eq!(expected.coordinate_systems[0].transform[0][0], 0.5);
    // SAFETY: the locale is a NUL-terminated string, and it applies to this thread only.
    let locale = unsafe {
        _configthreadlocale(ENABLE_PER_THREAD_LOCALE);
        setlocale(LC_ALL, c"de-DE".as_ptr())
    };
    assert!(!locale.is_null());
    assert_eq!(gifti::read(&path).unwrap(), expected);
    let copy = path.with_file_name("copy.surf.gii");
    gifti::write(&copy, &expected).unwrap();
    assert_eq!(gifti::read(&copy).unwrap(), expected);
    assert!(!std::fs::read_to_string(&copy).unwrap().contains("0,5"));
    // SAFETY: a null locale only returns the current name, a string that stays valid here.
    let current = unsafe { CStr::from_ptr(setlocale(LC_ALL, std::ptr::null())) };
    assert!(current.to_string_lossy().contains("de-DE"), "{current:?}");
}

/// Returns the folder `test_data/reference` and the numbers that NiBabel gave for its files.
fn nibabel_files() -> (PathBuf, serde_json::Value) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("test_data/reference");
    let text = std::fs::read(folder.join("reference.json")).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&text).unwrap();
    (folder, json["files"].clone())
}

/// Lists every number of a JSON value in order.
fn flat_numbers(value: &serde_json::Value) -> Vec<f64> {
    match value.as_array() {
        Some(items) => items.iter().flat_map(flat_numbers).collect(),
        None => vec![value.as_f64().expect("number")],
    }
}

fn assert_all_close(actual: impl IntoIterator<Item = f64>, expected: &serde_json::Value) {
    let (actual, expected) = (Vec::from_iter(actual), flat_numbers(expected));
    assert_eq!(actual.len(), expected.len());
    for (a, e) in actual.iter().zip(&expected) {
        assert!((a - e).abs() < 1e-5, "{actual:?} != {expected:?}");
    }
}

#[test]
fn cifti_files_from_nibabel_have_the_same_axes_and_values() {
    let (folder, files) = nibabel_files();
    for name in [
        "series.dtseries.nii",
        "scalars.dscalar.nii",
        "labels.dlabel.nii",
    ] {
        let expected = &files[name];
        let image = DenseCifti::open(folder.join(name)).unwrap();
        assert_eq!(
            serde_json::json!([image.rows(), image.columns()]),
            expected["shape"],
            "{name}"
        );
        let values = image.read_rows(0, image.rows()).unwrap();
        assert_all_close(values.into_iter().map(f64::from), &expected["values"]);

        let structures: Vec<_> = image
            .brain_models()
            .iter()
            .flat_map(|model| vec![&model.structure; model.count])
            .collect();
        assert_eq!(serde_json::json!(structures), expected["structures"]);
        let locations: Vec<_> = image
            .grayordinates()
            .iter()
            .map(|grayordinate| match grayordinate {
                Grayordinate::Vertex { vertex, .. } => vec![*vertex],
                Grayordinate::Voxel(voxel) => voxel.to_vec(),
            })
            .collect();
        assert_eq!(serde_json::json!(locations), expected["locations"]);

        let geometry = image.geometry();
        let affine = geometry.volume_affine.unwrap();
        assert_all_close(affine.into_iter().flatten(), &expected["affine"]);
        assert_eq!(
            serde_json::json!(geometry.volume_shape),
            expected["volumeShape"]
        );
        assert_eq!(
            serde_json::json!(geometry.vertex_counts),
            expected["surfaceSizes"]
        );
        match image.maps() {
            Maps::Series { start, step, count } => {
                assert_all_close([*start, *step, *count as f64], &expected["series"]);
            }
            Maps::Scalars { names } => assert_eq!(serde_json::json!(names), expected["names"]),
            Maps::Labels { names, tables } => {
                assert_eq!(serde_json::json!(names), expected["names"]);
                let labels = |table: &Vec<Label>| -> Vec<_> {
                    let entry = |label: &Label| (label.key, label.name.clone(), label.rgba);
                    table.iter().map(entry).collect()
                };
                let tables: Vec<_> = tables.iter().map(labels).collect();
                assert_eq!(serde_json::json!(tables), expected["labels"]);
            }
            other => panic!("{name}: {other:?}"),
        }
    }
}

#[test]
fn surfaces_and_volumes_from_nibabel_have_the_same_positions() {
    let (folder, files) = nibabel_files();
    let expected = &files["mesh.surf.gii"];
    let surface = neuroimg::gifti::read(folder.join("mesh.surf.gii")).unwrap();
    let vertices = surface.vertices.as_flattened().iter().copied();
    assert_all_close(vertices.map(f64::from), &expected["vertices"]);
    assert_eq!(serde_json::json!(surface.triangles), expected["triangles"]);
    let system = &surface.coordinate_systems[0];
    assert_eq!(
        serde_json::json!([system.data_space, system.transformed_space]),
        expected["spaces"]
    );
    assert_all_close(system.transform.into_iter().flatten(), &expected["affine"]);
    assert_eq!(serde_json::json!(surface.metadata), expected["metadata"]);
    assert_eq!(
        serde_json::json!(surface.pointset_metadata),
        expected["pointsetMetadata"]
    );

    // The third axis of this volume is reversed by a negative `pixdim[0]`.
    let expected = &files["reversed.nii"];
    let volume = neuroimg::read(folder.join("reversed.nii")).unwrap();
    assert_eq!(serde_json::json!(volume.dims), expected["shape"]);
    assert_all_close(volume.values().unwrap(), &expected["values"]);
    let affine = volume.geometry.affine.unwrap();
    assert_all_close(affine.into_iter().flatten(), &expected["affine"]);
    assert_all_close(volume.spacing, &expected["spacing"]);
}

#[test]
fn cifti_one_files_have_the_same_axes_and_values() {
    // The expected numbers are the text and the 32-bit floats of this file. Its header lists the
    // two matrix dimensions in the reverse order of version 2.
    let path = nibabel_files().0.join("cifti1_milliseconds.dtseries.nii");
    let image = DenseCifti::open(&path).unwrap();
    assert_eq!((image.rows(), image.columns()), (4, 3));
    assert_eq!(
        image.read_rows(0, 4).unwrap(),
        [0., 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11.]
    );
    assert_eq!(image.read_column(1).unwrap(), [1., 4., 7., 10.]);
    // The conversion from milliseconds is in double precision.
    assert_eq!(image.time_step(), Some(0.72));

    let left = "CIFTI_STRUCTURE_CORTEX_LEFT";
    let models: Vec<_> = image
        .brain_models()
        .iter()
        .map(|model| (model.structure.as_str(), model.offset, model.count))
        .collect();
    assert_eq!(
        models,
        [(left, 0, 2), ("CIFTI_STRUCTURE_THALAMUS_LEFT", 2, 2)]
    );
    let vertex = |vertex| Grayordinate::Vertex {
        structure: left.into(),
        vertex,
    };
    assert_eq!(
        image.grayordinates(),
        [
            vertex(0),
            vertex(2),
            Grayordinate::Voxel([0, 1, 2]),
            Grayordinate::Voxel([3, 2, 1]),
        ]
    );
    let geometry = image.geometry();
    assert_eq!(geometry.vertex_counts, [(left.to_owned(), 3)].into());
    assert_eq!(geometry.volume_shape, Some([4, 4, 4]));
    assert_eq!(
        geometry.volume_affine,
        Some([
            [2., 0., 0., 10.],
            [0., 2., 0., 20.],
            [0., 0., 2., 30.],
            [0., 0., 0., 1.],
        ])
    );
}
