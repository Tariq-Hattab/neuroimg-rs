// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads Neuroimaging Informatics Technology Initiative (NIfTI) files.
//!
//! A version 1 or 2 volume is a single file or a `.hdr`/`.img` pair. The offsets are from
//! [`nifti1.h`](https://github.com/NIFTI-Imaging/nifti_clib/blob/v3.0.1/niftilib/nifti1.h) and
//! [`nifti2.h`](https://github.com/NIFTI-Imaging/nifti_clib/blob/v3.0.1/nifti2/nifti2.h).
//! The [NIfTI-1](https://nifti.nimh.nih.gov/nifti-1/) and
//! [NIfTI-2](https://nifti.nimh.nih.gov/nifti-2/) pages describe them.
//!
//! The reader keeps every text field whole, including the unused fields `data_type` and `db_name`
//! in NIfTI-1 and `unused_str` in NIfTI-2.

use std::path::Path;

use crate::io::compression::decompress_gzip;
use crate::io::decode::{ByteOrder, HeaderReader, decode_binary_voxels, geometry_from_affine};
use crate::io::header_text::{
    MAX_SCAN_BYTES, find_strings, read_format_defined_text_field, read_free_text_field,
    scan_extension,
};
use crate::io::read_file;
use crate::volume::malformed;
use crate::volume::{
    Format, Geometry, HeaderReport, ReferenceSpace, Scale, Volume, VolumeError, VolumeResult,
    VoxelType,
};

/// The header size and the offsets of the text, quaternion and matrix fields in one version.
struct Layout {
    size: usize,
    descrip: usize,
    aux_file: usize,
    intent_name: usize,
    magic: usize,
    quatern_b: usize,
    srow_x: usize,
}

const NIFTI1: Layout = Layout {
    size: 348,
    descrip: 148,
    aux_file: 228,
    intent_name: 328,
    magic: 344,
    quatern_b: 256,
    srow_x: 280,
};
const NIFTI2: Layout = Layout {
    size: 540,
    descrip: 240,
    aux_file: 320,
    intent_name: 508,
    magic: 4,
    quatern_b: 352,
    srow_x: 400,
};

/// The numeric header fields of NIfTI-1 and NIfTI-2, under their names in the specification.
struct NiftiHeader {
    dim: Vec<i64>,
    pixdim: Vec<f64>,
    datatype: i64,
    bitpix: i64,
    /// `intent_p1`, `intent_p2` and `intent_p3`.
    intent_p: [f64; 3],
    intent_code: i64,
    dim_info: u8,
    slice_start: i64,
    slice_end: i64,
    slice_code: i64,
    slice_duration: f64,
    vox_offset: f64,
    scl_slope: f64,
    scl_inter: f64,
    cal_max: f64,
    cal_min: f64,
    toffset: f64,
    xyzt_units: i64,
    qform_code: i64,
    sform_code: i64,
    /// `quatern_b`, `quatern_c` and `quatern_d`.
    quatern: [f64; 3],
    /// `qoffset_x`, `qoffset_y` and `qoffset_z`.
    qoffset: [f64; 3],
    /// `srow_x`, `srow_y` and `srow_z`.
    srow: [[f64; 4]; 3],
}

/// Reads the numeric header fields at the offsets and widths of the file's version.
fn read_nifti_header(
    reader: &HeaderReader,
    is_nifti2: bool,
    layout: &Layout,
) -> VolumeResult<NiftiHeader> {
    let mut srow = [[0.0; 4]; 3];
    let width = if is_nifti2 { 8 } else { 4 };
    let real = |offset: usize| {
        if is_nifti2 {
            reader.f64(offset)
        } else {
            reader.f32(offset)
        }
    };
    for (row, values) in srow.iter_mut().enumerate() {
        for (column, value) in values.iter_mut().enumerate() {
            *value = real(layout.srow_x + (row * 4 + column) * width)?;
        }
    }
    let mut quatern = [0.0; 3];
    let mut qoffset = [0.0; 3];
    for (index, value) in quatern.iter_mut().chain(&mut qoffset).enumerate() {
        *value = real(layout.quatern_b + index * width)?;
    }
    if is_nifti2 {
        Ok(NiftiHeader {
            dim: (0..8)
                .map(|index| reader.i64(16 + index * 8))
                .collect::<VolumeResult<_>>()?,
            pixdim: (0..8)
                .map(|index| reader.f64(104 + index * 8))
                .collect::<VolumeResult<_>>()?,
            datatype: reader.i16(12)?.into(),
            bitpix: reader.i16(14)?.into(),
            intent_p: [reader.f64(80)?, reader.f64(88)?, reader.f64(96)?],
            intent_code: reader.i32(504)?.into(),
            dim_info: reader.bytes[524],
            slice_start: reader.i64(224)?,
            slice_end: reader.i64(232)?,
            slice_code: reader.i32(496)?.into(),
            slice_duration: reader.f64(208)?,
            vox_offset: reader.i64(168)? as f64,
            scl_slope: reader.f64(176)?,
            scl_inter: reader.f64(184)?,
            cal_max: reader.f64(192)?,
            cal_min: reader.f64(200)?,
            toffset: reader.f64(216)?,
            xyzt_units: reader.i32(500)?.into(),
            qform_code: reader.i32(344)?.into(),
            sform_code: reader.i32(348)?.into(),
            quatern,
            qoffset,
            srow,
        })
    } else {
        Ok(NiftiHeader {
            dim: (0..8)
                .map(|index| reader.i16(40 + index * 2).map(i64::from))
                .collect::<VolumeResult<_>>()?,
            pixdim: (0..8)
                .map(|index| reader.f32(76 + index * 4))
                .collect::<VolumeResult<_>>()?,
            datatype: reader.i16(70)?.into(),
            bitpix: reader.i16(72)?.into(),
            intent_p: [reader.f32(56)?, reader.f32(60)?, reader.f32(64)?],
            intent_code: reader.i16(68)?.into(),
            dim_info: reader.bytes[39],
            slice_start: reader.i16(74)?.into(),
            slice_end: reader.i16(120)?.into(),
            slice_code: reader.bytes[122].into(),
            slice_duration: reader.f32(132)?,
            vox_offset: reader.f32(108)?,
            scl_slope: reader.f32(112)?,
            scl_inter: reader.f32(116)?,
            cal_max: reader.f32(124)?,
            cal_min: reader.f32(128)?,
            toffset: reader.f32(136)?,
            xyzt_units: reader.bytes[123].into(),
            qform_code: reader.i16(252)?.into(),
            sform_code: reader.i16(254)?.into(),
            quatern,
            qoffset,
            srow,
        })
    }
}

fn voxel_type_from_datatype(datatype: i64) -> VolumeResult<VoxelType> {
    Ok(match datatype {
        2 => VoxelType::U8,
        4 => VoxelType::I16,
        8 => VoxelType::I32,
        16 => VoxelType::F32,
        32 => VoxelType::C64,
        64 => VoxelType::F64,
        128 => VoxelType::Rgb24,
        256 => VoxelType::I8,
        512 => VoxelType::U16,
        768 => VoxelType::U32,
        1024 => VoxelType::I64,
        1280 => VoxelType::U64,
        1536 => VoxelType::F128,
        1792 => VoxelType::C128,
        2048 => VoxelType::C256,
        2304 => VoxelType::Rgba32,
        other => {
            return Err(VolumeError::Unsupported(format!(
                "NIfTI datatype {other} is not decoded"
            )));
        }
    })
}

/// Reads an NIfTI volume from a file.
///
/// For automatic format detection, use [`crate::volume::read`].
///
/// # File pairs and geometry
///
/// For a file pair, pass the `.hdr` or `.hdr.gz` path. Either file can be compressed
/// independently. The reader tries both lower and upper case file extensions.
///
/// The reader uses the sform before the qform. It converts lengths in meters or
/// micrometers to millimeters and times in milliseconds or microseconds to seconds.
/// If `vox_offset` points inside a single-file header, the reader starts after the
/// header and records the correction in [`Volume::header`].
///
/// # Examples
///
/// ```
/// let image = neuroimg::nifti::read("test_data/vendor/volume/nibabel/anatomical.nii")?;
/// assert!(!image.data.is_empty());
/// # Ok::<(), neuroimg::VolumeError>(())
/// ```
///
/// # Errors
///
/// Returns [`VolumeError::Io`] if a file cannot be read and [`VolumeError::Malformed`] for
/// invalid headers, compressed data or voxel counts. For unsupported formats or voxel types,
/// the reader returns [`VolumeError::Unsupported`]. See [`crate::volume::read`] for details.
pub fn read(path: impl AsRef<Path>) -> VolumeResult<Volume> {
    let path = path.as_ref();
    let bytes = crate::io::read_bytes(path)?;
    try_decode(path, &bytes)
        .unwrap_or_else(|| Err(VolumeError::Unsupported("Unknown NIfTI header size".into())))
}

/// The header size identifies the byte order. Other sizes let detection try another format.
pub(crate) fn try_decode(path: &Path, bytes: &[u8]) -> Option<VolumeResult<Volume>> {
    let size = *bytes.first_chunk::<4>()?;
    let byte_order = if matches!(i32::from_le_bytes(size), 348 | 540) {
        ByteOrder::Little
    } else if matches!(i32::from_be_bytes(size), 348 | 540) {
        ByteOrder::Big
    } else {
        return None;
    };
    Some(decode(path, bytes, byte_order))
}

/// Reads a decompressed NIfTI file.
///
/// It also reads the `.img` file beside `path` when the `magic` field is `ni1` or `ni2`.
///
/// The first four bytes must hold a header size of 348 or 540 in one of the byte orders.
fn decode(path: &Path, bytes: &[u8], byte_order: ByteOrder) -> VolumeResult<Volume> {
    let reader = HeaderReader { bytes, byte_order };
    let is_nifti2 = reader.i32(0)? == 540;
    let layout = if is_nifti2 { &NIFTI2 } else { &NIFTI1 };
    if bytes.len() < layout.size {
        return Err(malformed(format!(
            "the file is {} bytes, but a NIfTI-{} header is {}",
            bytes.len(),
            if is_nifti2 { 2 } else { 1 },
            layout.size
        )));
    }
    let mut nifti_header = read_nifti_header(&reader, is_nifti2, layout)?;
    let mut header = HeaderReport::default();
    if byte_order == ByteOrder::Big {
        header.notes.push("The header is big-endian.".into());
    }

    if !is_nifti2 {
        header
            .text
            .push(read_free_text_field("data_type", &bytes[4..14]));
        header
            .text
            .push(read_free_text_field("db_name", &bytes[14..32]));
    }
    header.text.push(read_free_text_field(
        "descrip",
        &bytes[layout.descrip..layout.descrip + 80],
    ));
    header.text.push(read_free_text_field(
        "aux_file",
        &bytes[layout.aux_file..layout.aux_file + 24],
    ));
    header.text.push(read_free_text_field(
        "intent_name",
        &bytes[layout.intent_name..layout.intent_name + 16],
    ));
    let magic = read_format_defined_text_field("magic", &bytes[layout.magic..layout.magic + 4]);
    if is_nifti2 {
        header
            .text
            .push(read_free_text_field("unused_str", &bytes[525..540]));
    }
    let pair = match magic.value.as_str() {
        "n+1" | "n+2" => false,
        "ni1" | "ni2" => true,
        other => {
            return Err(VolumeError::Unsupported(format!(
                "The magic is {other:?}, so the file is not NIfTI. Analyze 7.5 files are not read"
            )));
        }
    };
    header.text.push(magic);
    header.fields = list_fields(&reader, &nifti_header, is_nifti2)?;
    // The header report keeps the stored numbers, so the conversion follows it.
    convert_units(&mut nifti_header);
    if let Some(unit) = match nifti_header.xyzt_units & 56 {
        32 => Some("hertz"),
        40 => Some("ppm"),
        48 => Some("rad/s"),
        _ => None,
    } && nifti_header.dim[0] >= 4
    {
        header
            .notes
            .push(format!("The spacing of the fourth axis is in {unit}."));
    }

    // Extensions sit between the 4-byte flag after the header and the voxels.
    let extensions_start = layout.size + 4;
    let mut data_start = nifti_header.vox_offset.max(0.0) as usize;
    if !pair && data_start < extensions_start {
        // nifti1.h: a smaller `vox_offset` in a .nii file is equivalent to 352.
        data_start = extensions_start;
        header.notes.push(format!(
            "The vox_offset {} is inside the header, so the voxels are read \
             from byte {extensions_start}.",
            nifti_header.vox_offset
        ));
    }
    let extensions_end = if pair {
        bytes.len()
    } else {
        data_start.min(bytes.len())
    };
    header.extension_flag = bytes.get(layout.size).is_some_and(|&flag| flag != 0);
    let mut offset = extensions_start;
    while header.extension_flag && offset + 8 <= extensions_end {
        let (esize, ecode) = (reader.i32(offset)?, reader.i32(offset + 4)?);
        let size = usize::try_from(esize).unwrap_or(0);
        if size < 16 || size % 16 != 0 || offset + size > extensions_end {
            header.notes.push(format!(
                "Extension {} at byte {offset} states {esize} bytes, which is not a positive \
                 multiple of 16 inside the header region. This extension and any after it are not \
                 read.",
                header.extensions.len()
            ));
            break;
        }
        header.extensions.push(scan_extension(
            header.extensions.len(),
            esize,
            ecode,
            &bytes[offset + 8..offset + size],
        ));
        header.extension_bytes += size as u64;
        offset += size;
    }
    for extension in header.extensions.iter().filter(|e| e.looks_like_dicom) {
        header.notes.push(format!(
            "Extension {} looks like a DICOM data set.",
            extension.index
        ));
    }

    // Scan up to the voxels, including the bytes after a malformed extension.
    let read_end = extensions_start + header.extension_bytes as usize;
    let scan_end = read_end.max(extensions_end).min(bytes.len());
    if scan_end > MAX_SCAN_BYTES {
        header.notes.push(format!(
            "The header region is {scan_end} bytes. The header strings come from the first \
             {MAX_SCAN_BYTES} only."
        ));
    }
    header.strings = find_strings(bytes, scan_end.min(MAX_SCAN_BYTES));

    let ndim = usize::try_from(nifti_header.dim[0])
        .ok()
        .filter(|ndim| (1..=7).contains(ndim))
        .ok_or_else(|| {
            malformed(format!(
                "dim[0] is {}, but NIfTI allows 1 to 7 dimensions",
                nifti_header.dim[0]
            ))
        })?;
    let mut dims = Vec::with_capacity(ndim);
    for (axis, &size) in nifti_header.dim.iter().enumerate().take(ndim + 1).skip(1) {
        dims.push(match usize::try_from(size) {
            Ok(size) if size > 0 => size,
            Err(_) if size > 0 => {
                return Err(malformed(format!(
                    "dim[{axis}] is {size}, which does not fit in memory"
                )));
            }
            _ if axis == 1 => {
                return Err(malformed(format!(
                    "dim[1] is {size}, but the first axis needs at least one voxel"
                )));
            }
            // nifti_clib 3.0.1 also reads a later axis with a size of 0 or less as one voxel.
            _ => {
                header.notes.push(format!(
                    "The size in dim[{axis}] is {size}, which is read as 1."
                ));
                1
            }
        });
    }
    let voxel_type = voxel_type_from_datatype(nifti_header.datatype)?;
    let data = if pair {
        let image_path = image_path(path)?;
        let image = read_file(&image_path)?;
        // An image file has no signature. Its first voxels can have the two bytes that start a gzip
        // file, so its name decides.
        let named_gz = image_path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("gz"));
        let image = if named_gz && image.starts_with(&[0x1f, 0x8b]) {
            decompress_gzip(&image)?
        } else {
            image
        };
        decode_binary_voxels(
            image.get(data_start..).unwrap_or_default(),
            &dims,
            voxel_type,
            byte_order,
        )?
    } else {
        decode_binary_voxels(
            bytes.get(data_start..).unwrap_or_default(),
            &dims,
            voxel_type,
            byte_order,
        )?
    };

    // A slope of 0 means no scaling. A slope of 1 with intercept 0 changes nothing. nifti1.h says
    // that color voxels of type `NIFTI_TYPE_RGB24` have no scaling.
    let (slope, intercept) = (nifti_header.scl_slope, nifti_header.scl_inter);
    let is_scaled = voxel_type != VoxelType::Rgb24
        && slope.is_finite()
        && slope != 0.0
        && (slope != 1.0 || intercept != 0.0);
    let scale = is_scaled.then_some(Scale {
        slope,
        intercept: if intercept.is_finite() {
            intercept
        } else {
            0.0
        },
    });
    let geometry = compute_geometry(&nifti_header, ndim);
    Ok(Volume {
        format: if is_nifti2 {
            Format::Nifti2
        } else {
            Format::Nifti1
        },
        dims,
        spacing: nifti_header.pixdim[1..=ndim].to_vec(),
        voxel_type,
        scale,
        geometry,
        header,
        data,
    })
}

/// Converts lengths to millimeters and times to seconds from the units in `xyzt_units`.
fn convert_units(nifti_header: &mut NiftiHeader) {
    // nifti1.h: bits 0 to 2 of `xyzt_units` hold the length unit, and bits 3 to 5 the time unit.
    let millimeters = |length: &mut f64| match nifti_header.xyzt_units & 7 {
        1 => *length *= 1e3,
        3 => *length /= 1e3,
        _ => {}
    };
    nifti_header.pixdim[1..4].iter_mut().for_each(millimeters);
    nifti_header.qoffset.iter_mut().for_each(millimeters);
    nifti_header.srow.iter_mut().flatten().for_each(millimeters);
    match nifti_header.xyzt_units & 56 {
        16 => nifti_header.pixdim[4] /= 1e3,
        24 => nifti_header.pixdim[4] /= 1e6,
        _ => {}
    }
}

/// Returns the path of the `.img` or `.img.gz` file beside a `.hdr` file.
///
/// When both or neither exist, the image has the compression of the header. An extension in upper
/// case is tried after the same extension in lower case.
fn image_path(path: &Path) -> VolumeResult<std::path::PathBuf> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_lowercase();
    let stem_length = if lower.ends_with(".hdr.gz") {
        name.len() - 7
    } else if lower.ends_with(".hdr") {
        name.len() - 4
    } else {
        return Err(malformed(format!(
            "{} has the magic of a .hdr/.img pair but is not named .hdr",
            path.display()
        )));
    };
    let extensions = if lower.ends_with(".gz") {
        [".img.gz", ".IMG.GZ", ".img", ".IMG"]
    } else {
        [".img", ".IMG", ".img.gz", ".IMG.GZ"]
    };
    let [first, others @ ..] = extensions
        .map(|extension| path.with_file_name(format!("{}{extension}", &name[..stem_length])));
    if first.exists() {
        return Ok(first);
    }
    Ok(others
        .into_iter()
        .find(|path| path.exists())
        .unwrap_or(first))
}

/// Returns the meaning of an `sform_code` or `qform_code`.
fn reference_space(code: i64) -> Option<ReferenceSpace> {
    match code {
        1 => Some(ReferenceSpace::Scanner),
        2 => Some(ReferenceSpace::Aligned),
        3 => Some(ReferenceSpace::Talairach),
        4 => Some(ReferenceSpace::Mni152),
        5 => Some(ReferenceSpace::OtherTemplate),
        _ => None,
    }
}

/// Computes the geometry from the sform, else from the qform, else from the spacing.
fn compute_geometry(nifti_header: &NiftiHeader, ndim: usize) -> Geometry {
    if nifti_header.sform_code > 0 {
        let [x, y, z] = nifti_header.srow;
        return Geometry {
            reference: reference_space(nifti_header.sform_code),
            ..geometry_from_affine("RAS", [x, y, z, [0.0, 0.0, 0.0, 1.0]], ndim)
        };
    }
    // `nifti_quatern_to_dmat44` in nifti_clib 3.0.1 also replaces a qform spacing of 0 or less
    // with 1.
    let pixdim = |index: usize| {
        if nifti_header.pixdim[index] > 0.0 {
            nifti_header.pixdim[index]
        } else {
            1.0
        }
    };
    if nifti_header.qform_code > 0 {
        // The header omits the first component of the unit quaternion, which is never negative.
        let [mut b, mut c, mut d] = nifti_header.quatern;
        let [x, y, z] = nifti_header.qoffset;
        let square = b * b + c * c + d * d;
        // Below this limit, rounding in the header gives a false first component. The limit is from
        // `nifti_quatern_to_dmat44` in nifti_clib 3.0.1.
        let a = if 1.0 - square < 1e-7 {
            let length = square.sqrt();
            (b, c, d) = (b / length, c / length, d / length);
            0.0
        } else {
            (1.0 - square).sqrt()
        };
        let rotation = [
            [
                a * a + b * b - c * c - d * d,
                2.0 * (b * c - a * d),
                2.0 * (b * d + a * c),
            ],
            [
                2.0 * (b * c + a * d),
                a * a + c * c - b * b - d * d,
                2.0 * (c * d - a * b),
            ],
            [
                2.0 * (b * d - a * c),
                2.0 * (c * d + a * b),
                a * a + d * d - c * c - b * b,
            ],
        ];
        let qfac = if nifti_header.pixdim[0] < 0.0 {
            -1.0
        } else {
            1.0
        };
        let zoom = [pixdim(1), pixdim(2), pixdim(3) * qfac];
        let row = |r: usize, offset: f64| {
            [
                rotation[r][0] * zoom[0],
                rotation[r][1] * zoom[1],
                rotation[r][2] * zoom[2],
                offset,
            ]
        };
        let affine = [row(0, x), row(1, y), row(2, z), [0.0, 0.0, 0.0, 1.0]];
        return Geometry {
            reference: reference_space(nifti_header.qform_code),
            ..geometry_from_affine("RAS", affine, ndim)
        };
    }
    let affine = [
        [pixdim(1), 0.0, 0.0, 0.0],
        [0.0, pixdim(2), 0.0, 0.0],
        [0.0, 0.0, pixdim(3), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut geometry = geometry_from_affine("", affine, ndim);
    geometry.affine = None;
    geometry
}

/// Formats a number with at most six decimal places.
fn format_rounded(value: f64) -> String {
    ((value * 1e6).round() / 1e6).to_string()
}

fn format_numbers(values: &[f64]) -> String {
    values
        .iter()
        .map(|&value| format_rounded(value))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_code(code: i64, name: Option<&str>) -> String {
    format!("{code} ({})", name.unwrap_or("unrecognized"))
}

/// Lists the header fields with their stored values as text.
fn list_fields(
    reader: &HeaderReader,
    nifti_header: &NiftiHeader,
    is_nifti2: bool,
) -> VolumeResult<Vec<(String, String)>> {
    let datatype = match nifti_header.datatype {
        0 => Some("unknown"),
        1 => Some("binary"),
        other => voxel_type_from_datatype(other).ok().map(VoxelType::name),
    };
    let intent = match nifti_header.intent_code {
        0 => Some("none"),
        2 => Some("correlation"),
        3 => Some("t-test"),
        4 => Some("f-test"),
        5 => Some("z-score"),
        6 => Some("chi-squared"),
        7 => Some("beta"),
        8 => Some("binomial"),
        9 => Some("gamma"),
        10 => Some("poisson"),
        11 => Some("normal"),
        12 => Some("noncentral f-test"),
        13 => Some("noncentral chi-squared"),
        14 => Some("logistic"),
        15 => Some("laplace"),
        16 => Some("uniform"),
        17 => Some("noncentral t-test"),
        18 => Some("weibull"),
        19 => Some("chi"),
        20 => Some("inverse gaussian"),
        21 => Some("extreme value"),
        22 => Some("p-value"),
        23 => Some("log p-value"),
        24 => Some("log10 p-value"),
        1001 => Some("estimate"),
        1002 => Some("label"),
        1003 => Some("neuroname"),
        1004 => Some("matrix"),
        1005 => Some("symmetric matrix"),
        1006 => Some("displacement vector"),
        1007 => Some("vector"),
        1008 => Some("pointset"),
        1009 => Some("triangle"),
        1010 => Some("quaternion"),
        1011 => Some("dimensionless"),
        2001 => Some("time series"),
        2002 => Some("node index"),
        2003 => Some("rgb vector"),
        2004 => Some("rgba vector"),
        2005 => Some("shape"),
        2006 => Some("fsl fnirt displacement field"),
        2007 => Some("fsl cubic spline coefficients"),
        2008 => Some("fsl dct coefficients"),
        2009 => Some("fsl quadratic spline coefficients"),
        2016 => Some("fsl topup cubic spline coefficients"),
        2017 => Some("fsl topup quadratic spline coefficients"),
        2018 => Some("fsl topup field"),
        _ => None,
    };
    let xform = |code: i64| {
        format_code(
            code,
            [
                "unknown",
                "scanner anatomical",
                "aligned anatomical",
                "Talairach",
                "MNI 152",
                "other template",
            ]
            .get(usize::try_from(code).unwrap_or(usize::MAX))
            .copied(),
        )
    };
    let space = match nifti_header.xyzt_units & 7 {
        0 => "unknown",
        1 => "meters",
        2 => "millimeters",
        3 => "micrometers",
        _ => "unregistered",
    };
    let time = match nifti_header.xyzt_units & 56 {
        0 => "unknown",
        8 => "seconds",
        16 => "milliseconds",
        24 => "microseconds",
        32 => "hertz",
        40 => "ppm",
        48 => "rad/s",
        _ => "unregistered",
    };

    let dims: Vec<String> = nifti_header.dim.iter().map(i64::to_string).collect();
    let mut list = vec![
        (
            "sizeof_hdr",
            if is_nifti2 { "540" } else { "348" }.to_owned(),
        ),
        ("dim", dims.join(", ")),
        ("dim_info", nifti_header.dim_info.to_string()),
        ("intent_code", format_code(nifti_header.intent_code, intent)),
        (
            "intent_p1 / p2 / p3",
            format_numbers(&nifti_header.intent_p),
        ),
        ("datatype", format_code(nifti_header.datatype, datatype)),
        ("bitpix", nifti_header.bitpix.to_string()),
        (
            "slice_start / slice_end",
            format!("{} / {}", nifti_header.slice_start, nifti_header.slice_end),
        ),
        ("slice_code", nifti_header.slice_code.to_string()),
        ("slice_duration", nifti_header.slice_duration.to_string()),
        ("pixdim", format_numbers(&nifti_header.pixdim)),
        ("vox_offset", nifti_header.vox_offset.to_string()),
        (
            "scl_slope / scl_inter",
            format!("{} / {}", nifti_header.scl_slope, nifti_header.scl_inter),
        ),
        (
            "cal_max / cal_min",
            format!("{} / {}", nifti_header.cal_max, nifti_header.cal_min),
        ),
        ("toffset", nifti_header.toffset.to_string()),
        (
            "xyzt_units",
            format!("{} (space: {space}, time: {time})", nifti_header.xyzt_units),
        ),
        ("qform_code", xform(nifti_header.qform_code)),
        ("sform_code", xform(nifti_header.sform_code)),
        ("quatern_b / c / d", format_numbers(&nifti_header.quatern)),
        ("qoffset_x / y / z", format_numbers(&nifti_header.qoffset)),
        ("srow_x", format_numbers(&nifti_header.srow[0])),
        ("srow_y", format_numbers(&nifti_header.srow[1])),
        ("srow_z", format_numbers(&nifti_header.srow[2])),
    ];
    if is_nifti2 {
        let eol: Vec<String> = reader.bytes[8..12]
            .iter()
            .map(|byte| format!("{byte:#04x}"))
            .collect();
        list.push(("eol_check", eol.join(" ")));
    } else {
        list.push(("extents", reader.i32(32)?.to_string()));
        list.push(("session_error", reader.i16(36)?.to_string()));
        list.push((
            "regular",
            read_format_defined_text_field("regular", &reader.bytes[38..39]).value,
        ));
        list.push((
            "glmax / glmin",
            format!("{} / {}", reader.i32(140)?, reader.i32(144)?),
        ));
    }
    Ok(list
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect())
}
