// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Defines a volume, its geometry, its header and its voxel types.

use std::fmt;

use serde::{Serialize, Serializer};

use super::error::malformed;
use super::{FoundString, VolumeError, VolumeResult};

mod sealed {
    pub trait Scalar: Sized {
        fn append_bytes(self, output: &mut Vec<u8>);
        fn read_bytes(bytes: &[u8]) -> Self;
    }
}

/// A scalar voxel stored as a fixed-width integer or floating-point number.
///
/// Only `u8`, `i8`, `u16`, `i16`, `u32`, `i32`, `u64`, `i64`, `f32` and `f64` implement this trait.
/// See [`Volume::from_voxels`] and [`Volume::stored_voxels`].
pub trait ScalarVoxel: sealed::Scalar + Copy {
    /// The voxel type that holds this number without conversion.
    const VOXEL_TYPE: VoxelType;
}

macro_rules! scalar_voxels {
    ($($number:ty => $kind:ident),+ $(,)?) => {$(
        impl ScalarVoxel for $number {
            const VOXEL_TYPE: VoxelType = VoxelType::$kind;
        }

        impl sealed::Scalar for $number {
            fn append_bytes(self, output: &mut Vec<u8>) {
                output.extend_from_slice(&self.to_le_bytes());
            }

            fn read_bytes(bytes: &[u8]) -> Self {
                let mut array = [0; size_of::<Self>()];
                array.copy_from_slice(bytes);
                Self::from_le_bytes(array)
            }
        }
    )+};
}

scalar_voxels! {
    u8 => U8, i8 => I8, u16 => U16, i16 => I16, u32 => U32, i32 => I32,
    u64 => U64, i64 => I64, f32 => F32, f64 => F64,
}

/// The file format of a volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Format {
    /// Neuroimaging Informatics Technology Initiative (NIfTI) version 1.
    ///
    /// The volume is a single file or a `.hdr`/`.img` pair.
    Nifti1,
    /// NIfTI version 2, as a single file or a `.hdr`/`.img` pair.
    Nifti2,
    /// FreeSurfer Massachusetts General Hospital (MGH), in `.mgh` and `.mgz` files.
    Mgh,
    /// Nearly Raw Raster Data (NRRD), with the voxels after the header or in separate data files.
    Nrrd,
    /// MetaImage, with the voxels after the header or in separate data files.
    MetaImage,
}

impl Format {
    /// Returns the serialized name: `nifti-1`, `nifti-2`, `mgh`, `nrrd` or `metaimage`.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::volume::Format;
    ///
    /// assert_eq!(Format::Nifti1.name(), "nifti-1");
    /// ```
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Nifti1 => "nifti-1",
            Self::Nifti2 => "nifti-2",
            Self::Mgh => "mgh",
            Self::Nrrd => "nrrd",
            Self::MetaImage => "metaimage",
        }
    }
}

impl fmt::Display for Format {
    /// Writes the [`name`](Self::name).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl Serialize for Format {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

/// The type of one voxel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum VoxelType {
    /// Unsigned 8-bit integer.
    U8,
    /// Signed 8-bit integer.
    I8,
    /// Unsigned 16-bit integer.
    U16,
    /// Signed 16-bit integer.
    I16,
    /// Unsigned 32-bit integer.
    U32,
    /// Signed 32-bit integer.
    I32,
    /// Unsigned 64-bit integer.
    U64,
    /// Signed 64-bit integer.
    I64,
    /// 32-bit float.
    F32,
    /// 64-bit float.
    F64,
    /// 128-bit float.
    F128,
    /// Complex number of two 32-bit floats.
    C64,
    /// Complex number of two 64-bit floats.
    C128,
    /// Complex number of two 128-bit floats.
    C256,
    /// Red, green and blue bytes.
    Rgb24,
    /// Red, green, blue and alpha bytes.
    Rgba32,
}

impl VoxelType {
    /// Returns the serialized name of the type, such as `uint8` or `float32`.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::volume::VoxelType;
    ///
    /// assert_eq!(VoxelType::F32.name(), "float32");
    /// ```
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "uint8",
            Self::I8 => "int8",
            Self::U16 => "uint16",
            Self::I16 => "int16",
            Self::U32 => "uint32",
            Self::I32 => "int32",
            Self::U64 => "uint64",
            Self::I64 => "int64",
            Self::F32 => "float32",
            Self::F64 => "float64",
            Self::F128 => "float128",
            Self::C64 => "complex64",
            Self::C128 => "complex128",
            Self::C256 => "complex256",
            Self::Rgb24 => "rgb24",
            Self::Rgba32 => "rgba32",
        }
    }

    /// Returns the number of bytes per voxel.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::volume::VoxelType;
    ///
    /// assert_eq!(VoxelType::I16.size(), 2);
    /// assert_eq!(VoxelType::Rgb24.size(), 3);
    /// ```
    #[must_use]
    pub fn size(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::Rgb24 => 3,
            Self::U32 | Self::I32 | Self::F32 | Self::Rgba32 => 4,
            Self::U64 | Self::I64 | Self::F64 | Self::C64 => 8,
            Self::F128 | Self::C128 => 16,
            Self::C256 => 32,
        }
    }

    /// Returns the number of bytes in one component of a voxel.
    ///
    /// Each part of a complex number is one component, and so is each byte of a color voxel.
    /// A change of byte order reverses the bytes of each component on its own.
    pub(crate) fn component_size(self) -> usize {
        match self {
            Self::Rgb24 | Self::Rgba32 => 1,
            Self::C64 => 4,
            Self::C128 => 8,
            Self::C256 => 16,
            _ => self.size(),
        }
    }

    /// Returns whether [`Volume::values`] decodes this type.
    ///
    /// Complex, color and 128-bit float types give `false`.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::volume::VoxelType;
    ///
    /// assert!(VoxelType::F32.is_decodable());
    /// assert!(!VoxelType::Rgb24.is_decodable());
    /// ```
    #[must_use]
    pub fn is_decodable(self) -> bool {
        !matches!(
            self,
            Self::F128 | Self::C64 | Self::C128 | Self::C256 | Self::Rgb24 | Self::Rgba32
        )
    }

    /// Decodes one little-endian voxel of a type for which [`VoxelType::is_decodable`] is `true`.
    ///
    /// Any other type gives a wrong number or panics.
    fn decode(self, bytes: &[u8]) -> f64 {
        fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
            let mut out = [0; N];
            out.copy_from_slice(&bytes[..N]);
            out
        }
        match self {
            Self::U8 => f64::from(bytes[0]),
            Self::I8 => f64::from(bytes[0].cast_signed()),
            Self::U16 => f64::from(u16::from_le_bytes(array(bytes))),
            Self::I16 => f64::from(i16::from_le_bytes(array(bytes))),
            Self::U32 => f64::from(u32::from_le_bytes(array(bytes))),
            Self::I32 => f64::from(i32::from_le_bytes(array(bytes))),
            Self::U64 => u64::from_le_bytes(array(bytes)) as f64,
            Self::I64 => i64::from_le_bytes(array(bytes)) as f64,
            Self::F32 => f64::from(f32::from_le_bytes(array(bytes))),
            _ => f64::from_le_bytes(array(bytes)),
        }
    }
}

impl fmt::Display for VoxelType {
    /// Writes the [`name`](Self::name).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl Serialize for VoxelType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

/// A linear map from stored values to scaled values: `stored * slope + intercept`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scale {
    /// The factor.
    pub slope: f64,
    /// The intercept, which is `scl_inter` in a NIfTI header.
    pub intercept: f64,
}

/// What the positions of a volume refer to, as stated by a NIfTI `sform_code` or `qform_code`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum ReferenceSpace {
    /// The scanner. This is code 1.
    Scanner,
    /// Another image or an anatomical "truth", to which the volume is aligned. This is code 2.
    Aligned,
    /// The Talairach atlas. This is code 3.
    Talairach,
    /// The Montreal Neurological Institute (MNI) 152 template. This is code 4.
    Mni152,
    /// Another template. This is code 5.
    OtherTemplate,
}

/// Where the voxels are in space.
///
/// NIfTI positions are in millimeters, or as stored when the header states no length unit.
/// MGH positions are in millimeters. NRRD and MetaImage positions are in the units of the file.
///
/// # Examples
///
/// ```
/// let geometry = neuroimg::read("test_data/vendor/volume/nibabel/test.mgz")?.geometry;
/// assert_eq!(geometry.space, "RAS");
/// assert!(geometry.affine.is_some());
/// # Ok::<(), neuroimg::VolumeError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Geometry {
    /// The coordinate space, or an empty string when the file states none.
    ///
    /// The [module documentation](super#coordinate-spaces) defines `RAS` and `LPS`.
    ///
    /// # Values by format
    ///
    /// - NIfTI: `RAS`, or empty when neither `sform_code` nor `qform_code` is positive
    /// - MGH: `RAS`
    /// - NRRD: the text of the `space` field, such as `left-posterior-superior`
    /// - MetaImage: `LPS`
    pub space: String,
    /// The position of the first voxel, with one number for each world coordinate.
    ///
    /// A MetaImage or NRRD field can hold more or fewer numbers.
    ///
    /// # Position from `axis mins`
    ///
    /// Without `space origin` and `space directions`, an NRRD position comes from `axis mins`. It
    /// is the minimum of an axis whose `centers` value is `node`. For other axes, it is half a
    /// spacing after the minimum.
    ///
    /// An axis without a minimum gets NaN. So does an axis with neither a spacing nor a maximum,
    /// unless its `centers` value is `node`. The list from `axis mins` is empty when it has no
    /// finite number.
    ///
    /// # Files without a position
    ///
    /// - NIfTI: `[0, 0, 0]`
    /// - MGH: the first voxel of a volume that is centered at 0
    /// - NRRD: empty
    /// - MetaImage: 0 for each axis
    pub origin: Vec<f64>,
    /// The direction in which each axis points, one vector for each axis.
    ///
    /// # Values by format
    ///
    /// Vectors are scaled to length 1, except in MetaImage files. A zero vector stays zero.
    ///
    /// - NIfTI: the first three axes only. They are the rows of the identity matrix when neither
    ///   `sform_code` nor `qform_code` is positive.
    /// - MGH: the first three axes
    /// - NRRD: the `space directions` field. An empty vector marks an axis that is not spatial.
    ///   Without the field, `kinds` can mark such an axis, and the other axes get the rows of an
    ///   identity matrix. The list is empty without the field when every axis is spatial.
    /// - MetaImage: the rows of `TransformMatrix`, else `Rotation`, else `Orientation`, as stored.
    ///   A file with none of them gets the rows of the identity matrix.
    pub direction: Vec<Vec<f64>>,
    /// The matrix from voxel indices to positions in `space`, row by row.
    ///
    /// The formats that set it have the space `RAS`. To set it on an NRRD or MetaImage volume, also
    /// set `space` to the space of the matrix.
    ///
    /// # Values by format
    ///
    /// - NIfTI: the sform, which is the matrix in `srow_x`, `srow_y` and `srow_z`, when
    ///   `sform_code` is positive. Else it is the qform, the matrix from the quaternion, offset and
    ///   `pixdim` fields, when `qform_code` is positive. Else it is `None`. In the qform, a spacing
    ///   of 0 or less counts as 1.
    /// - MGH: always a matrix. When `goodRASFlag` is not positive, it is the default of the format,
    ///   with coronal slices of 1 mm voxels centered at 0.
    /// - NRRD and MetaImage: always `None`
    pub affine: Option<[[f64; 4]; 4]>,
    /// What the positions refer to, such as the scanner or a template.
    ///
    /// # Values by format
    ///
    /// - NIfTI: the meaning of the code whose matrix is in `affine`. It is `None` without a matrix
    ///   and for a code above 5.
    /// - MGH, NRRD and MetaImage: always `None`
    pub reference: Option<ReferenceSpace>,
}

/// A header text field, without trailing NUL padding or the whitespace around an NRRD comment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TextField {
    /// The field name. Each NRRD comment is named `comment`.
    pub name: String,
    /// The text without trailing NUL padding.
    ///
    /// Bytes outside printable ASCII appear as `\xNN`. A backslash in the file is not escaped, so
    /// the text `\x00` in a file looks the same as an escaped NUL.
    pub value: String,
    /// The bytes of the field without trailing NUL padding.
    #[serde(skip)]
    pub raw: Vec<u8>,
    /// Whether the field can hold arbitrary text. It is `false` only for the NIfTI `magic`.
    pub free_text: bool,
    /// Whether other bytes follow a NUL inside the field. Readers of C strings stop there.
    pub hidden_after_nul: bool,
}

/// A NIfTI header extension and the printable strings in its payload.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Extension {
    /// Zero-based position in the extension list.
    pub index: usize,
    /// Total bytes, including the 8 bytes of `esize` and `ecode`.
    pub esize: i32,
    /// The extension code, from the `NIFTI_ECODE` list in `nifti2_io.h`.
    pub ecode: i32,
    /// The name of the code, or `unregistered`.
    ///
    /// Code 36 gives `Agilent procpar`. The NIfTI list marks that code as unassigned.
    pub ecode_name: String,
    /// The first 500 printable ASCII strings of at least four characters.
    ///
    /// Their offsets count from the start of the payload.
    pub strings: Vec<FoundString>,
    /// The number of strings in the payload, or `None` when `strings` lists them all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_strings: Option<usize>,
    /// Whether the extension looks like a Digital Imaging and Communications in Medicine (DICOM)
    /// data set.
    ///
    /// # Checks
    ///
    /// The value is `true` when the code is 2, when the payload has `DICM` at byte 128, or when one
    /// of `strings` contains `DICM`. A data set without these marks gives `false`.
    pub looks_like_dicom: bool,
}

/// The fields, text and extensions in a volume file's header.
///
/// # Examples
///
/// ```
/// let header = neuroimg::read("test_data/vendor/volume/nibabel/example4d.nii.gz")?.header;
/// let descrip = header.text.iter().find(|field| field.name == "descrip");
/// assert!(descrip.is_some_and(|field| field.hidden_after_nul));
/// assert_eq!(header.extensions[0].ecode_name, "comment");
/// # Ok::<(), neuroimg::VolumeError>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct HeaderReport {
    /// Header field names with their values as text, in the units of the file.
    ///
    /// The NIfTI `intent_p`, `pixdim`, `quatern`, `qoffset` and `srow` values are rounded to six
    /// decimal places. The MGH repetition time `TR` is in milliseconds.
    pub fields: Vec<(String, String)>,
    /// The NIfTI character fields, or the comments, key/value pairs and `content` field of NRRD.
    ///
    /// The list is empty for MGH and MetaImage.
    pub text: Vec<TextField>,
    /// Whether the NIfTI extension flag is set. It can be set when `extensions` is empty.
    pub extension_flag: bool,
    /// The sum of `esize` over `extensions`.
    pub extension_bytes: u64,
    /// The NIfTI header extensions, up to the first one with a malformed size.
    pub extensions: Vec<Extension>,
    /// Printable ASCII strings of at least four characters in the header.
    ///
    /// The scan covers the first 16 MiB of the header. In MGH files it also covers the first
    /// 16 MiB after the voxels, where scan parameters and tags are stored.
    pub strings: Vec<FoundString>,
    /// Remarks on the file, such as a big-endian NIfTI header.
    ///
    /// In NIfTI and MGH files, a note says when the scan for `strings` stopped early. NRRD and
    /// MetaImage files get no such note.
    pub notes: Vec<String>,
}

/// A volume: its voxels, geometry and header.
///
/// [`Volume::new`] creates a volume, and [`read`](super::read) reads one from a file.
///
/// # Examples
///
/// ```
/// let volume = neuroimg::read("test_data/vendor/volume/nibabel/test.mgz")?;
/// assert_eq!(volume.dims, [3, 4, 5, 2]);
/// # Ok::<(), neuroimg::VolumeError>(())
/// ```
///
/// # Equality
///
/// A NaN is not equal to itself. A volume with a NaN in `spacing` or `geometry` is therefore not
/// equal to its own clone.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Volume {
    /// The file format of a volume that was read.
    ///
    /// It is [`Format::Nifti2`] for a new volume. [`nifti::write`](crate::nifti::write) ignores it.
    pub format: Format,
    /// The number of voxels along each axis.
    ///
    /// An MGH frame axis of length 1 is left out. A NIfTI size of 0 or less after the first axis
    /// counts as 1, and a note in [`HeaderReport::notes`] states it.
    pub dims: Vec<usize>,
    /// The distance between neighboring voxels along each axis.
    ///
    /// # Values by format
    ///
    /// - NIfTI: `pixdim`, with lengths converted to millimeters and times to seconds. A value
    ///   without a length or time unit is as stored. Values can be 0 or negative.
    /// - MGH: millimeters. The first three values are 1 when `goodRASFlag` is not positive. The
    ///   fourth value is the repetition time in seconds, or 0 when the file has none.
    /// - NRRD: the length of the `space directions` vector. An axis without a vector has its value
    ///   in `spacings`. Without that value, it has the distance from `axis mins` to `axis maxs`,
    ///   divided by the number of voxels. The divisor is one less when `centers` is `node`. Without
    ///   these limits, it has 1. Without `space directions`, a `nan` in `spacings` stays NaN when
    ///   the axis limits give no spacing.
    /// - MetaImage: `ElementSpacing`, else `ElementSize`, else 1 for each axis. The field can hold
    ///   more or fewer numbers than `dims`.
    pub spacing: Vec<f64>,
    /// The type of the voxels in `data`.
    pub voxel_type: VoxelType,
    /// The scaling that [`Volume::values`] applies, or `None` when it applies none.
    ///
    /// # Values by format
    ///
    /// - NIfTI: the scaling in the header. It is `None` when `scl_slope` is 0 or not finite, and
    ///   when `scl_slope` is 1 and `scl_inter` is 0. A `scl_inter` that is not finite becomes 0.
    ///   It is also `None` for [`VoxelType::Rgb24`], which `nifti1.h` excludes from scaling.
    /// - MGH: always `None`
    /// - NRRD and MetaImage: always `None`. [`HeaderReport::fields`] lists the fields that describe
    ///   a scaling, such as `old min` and `ElementToIntensityFunctionSlope`. The reader does not
    ///   apply them.
    pub scale: Option<Scale>,
    /// Where the voxels are in space.
    pub geometry: Geometry,
    /// The fields, text and extensions in the header.
    pub header: HeaderReport,
    /// The stored voxels before scaling, in little-endian byte order with the first axis fastest.
    #[serde(skip)]
    pub data: Vec<u8>,
}

impl Volume {
    /// Creates a volume without scaling, position or header fields.
    ///
    /// `spacing` holds one distance for each axis. `data` holds the voxels in little-endian byte
    /// order with the first axis fastest.
    ///
    /// # Errors
    ///
    /// Returns [`VolumeError::Malformed`] for missing or empty axes, missing or extra spacing
    /// values or a byte count that does not match `dims` and `voxel_type`.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::volume::{Volume, VoxelType};
    ///
    /// let mut volume = Volume::new(
    ///     vec![2, 1, 1],
    ///     vec![2.0, 2.0, 3.0],
    ///     VoxelType::I16,
    ///     [5i16, -7].into_iter().flat_map(i16::to_le_bytes).collect(),
    /// )?;
    /// assert_eq!(volume.values()?, [5.0, -7.0]);
    ///
    /// // State where the first voxel is.
    /// volume.geometry.space = "RAS".into();
    /// volume.geometry.origin = vec![-90.0, -126.0, -72.0];
    /// # Ok::<(), neuroimg::VolumeError>(())
    /// ```
    ///
    /// # Units
    ///
    /// [`nifti::write`](crate::nifti::write) requires spacing in millimeters and seconds.
    pub fn new(
        dims: Vec<usize>,
        spacing: Vec<f64>,
        voxel_type: VoxelType,
        data: Vec<u8>,
    ) -> VolumeResult<Self> {
        if spacing.len() != dims.len() {
            return Err(malformed(format!(
                "{} spacing values do not match {} axes",
                spacing.len(),
                dims.len()
            )));
        }
        let volume = Self {
            format: Format::Nifti2,
            dims,
            spacing,
            voxel_type,
            scale: None,
            geometry: Geometry::default(),
            header: HeaderReport::default(),
            data,
        };
        volume.check_data_length()?;
        Ok(volume)
    }

    /// Creates a volume from stored voxels, with the first axis fastest.
    ///
    /// The type of each voxel sets [`Volume::voxel_type`]. Spacing uses the same units as
    /// [`Volume::new`].
    ///
    /// # Errors
    ///
    /// Returns [`VolumeError::Malformed`] for missing or empty axes or missing or extra spacing
    /// values. It also returns this error if the voxel count differs from the product of the sizes.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::Volume;
    /// let voxels = [u64::MAX, 1];
    /// let image = Volume::from_voxels(vec![2], vec![1.], &voxels)?;
    /// assert_eq!(image.stored_voxels::<u64>()?, voxels);
    /// # Ok::<(), neuroimg::VolumeError>(())
    /// ```
    pub fn from_voxels<T: ScalarVoxel>(
        dims: Vec<usize>,
        spacing: Vec<f64>,
        voxels: &[T],
    ) -> VolumeResult<Self> {
        if Self::voxel_count(&dims)? != voxels.len() {
            return Err(malformed("Voxel count does not match the dimensions"));
        }
        let mut data = Vec::with_capacity(size_of_val(voxels));
        for &voxel in voxels {
            voxel.append_bytes(&mut data);
        }
        Self::new(dims, spacing, T::VOXEL_TYPE, data)
    }

    /// Returns the stored voxels without scaling or conversion to [`f64`].
    ///
    /// # Errors
    ///
    /// Returns [`VolumeError::Malformed`] if the dimensions or byte count are invalid.
    /// Returns [`VolumeError::TypeMismatch`] if `T` differs from the stored type.
    ///
    /// # Examples
    ///
    /// ```
    /// let image = neuroimg::Volume::from_voxels(vec![2], vec![1.], &[-1i16, 2])?;
    /// assert_eq!(image.stored_voxels::<i16>()?, [-1, 2]);
    /// assert!(image.stored_voxels::<u16>().is_err());
    /// # Ok::<(), neuroimg::VolumeError>(())
    /// ```
    pub fn stored_voxels<T: ScalarVoxel>(&self) -> VolumeResult<Vec<T>> {
        if T::VOXEL_TYPE != self.voxel_type {
            return Err(VolumeError::TypeMismatch {
                stored: self.voxel_type,
                requested: T::VOXEL_TYPE,
            });
        }
        self.check_data_length()?;
        Ok(self
            .data
            .chunks_exact(size_of::<T>())
            .map(T::read_bytes)
            .collect())
    }

    /// Checks that `data` holds the bytes that `dims` and `voxel_type` call for.
    fn check_data_length(&self) -> VolumeResult<()> {
        if self.dims.is_empty() || self.dims.contains(&0) {
            return Err(malformed(
                "A volume requires at least one axis and nonzero axis lengths",
            ));
        }
        if Self::byte_count(&self.dims, self.voxel_type)? != self.data.len() {
            return Err(malformed(
                "Voxel bytes do not match the declared dimensions and voxel type",
            ));
        }
        Ok(())
    }

    /// Returns each voxel as `stored * slope + intercept`, with the first axis fastest.
    ///
    /// The slope and intercept are in [`Volume::scale`]. Without a scale, the values are the stored
    /// ones. Integers beyond 2^53 are rounded to the nearest [`f64`].
    ///
    /// # Examples
    ///
    /// ```
    /// let volume = neuroimg::read("test_data/reference/reversed.nii")?;
    /// let values = volume.values()?;
    /// assert_eq!(values.len(), 24);
    /// assert_eq!(values[..3], [-3.0, -2.5, -2.0]);
    /// # Ok::<(), neuroimg::VolumeError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`VolumeError::Unsupported`] when [`VoxelType::is_decodable`] is `false`.
    /// Returns [`VolumeError::Malformed`] for missing or empty axes or a byte count that does
    /// not match `dims` and `voxel_type`.
    pub fn values(&self) -> VolumeResult<Vec<f64>> {
        if !self.voxel_type.is_decodable() {
            return Err(VolumeError::Unsupported(format!(
                "{} voxels cannot be read as one 64-bit number",
                self.voxel_type.name()
            )));
        }
        self.check_data_length()?;
        let scale = self.scale.unwrap_or(Scale {
            slope: 1.0,
            intercept: 0.0,
        });
        Ok(self
            .data
            .chunks_exact(self.voxel_type.size())
            .map(|bytes| self.voxel_type.decode(bytes) * scale.slope + scale.intercept)
            .collect())
    }

    pub(crate) fn voxel_count(dims: &[usize]) -> VolumeResult<usize> {
        dims.iter()
            .try_fold(1usize, |total, &dim| total.checked_mul(dim))
            .ok_or_else(|| malformed(format!("dimensions {dims:?} overflow")))
    }

    pub(crate) fn byte_count(dims: &[usize], voxel_type: VoxelType) -> VolumeResult<usize> {
        Self::voxel_count(dims)?
            .checked_mul(voxel_type.size())
            .ok_or_else(|| malformed(format!("dimensions {dims:?} overflow")))
    }
}
