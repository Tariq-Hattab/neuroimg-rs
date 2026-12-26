# neuroimg

[![Rust 1.95+](https://img.shields.io/badge/Rust-1.95%2B-b7410e)](Cargo.toml)
[![Checks](https://github.com/Tariq-Hattab/neuroimg-rs/actions/workflows/checks.yml/badge.svg?branch=main)](https://github.com/Tariq-Hattab/neuroimg-rs/actions/workflows/checks.yml)
[![License](https://img.shields.io/badge/license-%28MIT%20OR%20Apache--2.0%29%20AND%20BSD--2--Clause-blue)](#license)
<!--
[![crates.io](https://img.shields.io/crates/v/neuroimg.svg)](https://crates.io/crates/neuroimg)
[![docs.rs](https://docs.rs/neuroimg/badge.svg)](https://docs.rs/neuroimg)
-->

`neuroimg` is a Rust library for brain image volumes, cortical surfaces and dense matrices.

| Module | File type | Common extensions | Read | Write |
| --- | --- | --- | --- | --- |
| `nifti` | [NIfTI-1][nifti-1] and [NIfTI-2][nifti-2] volumes | `.nii`, `.nii.gz` | Yes | Yes |
| `mgh` | [FreeSurfer volumes][mgh] | `.mgh`, `.mgz` | Yes | No |
| `nrrd` | [Nearly Raw Raster Data][nrrd] | `.nrrd`, `.nhdr` | Yes | No |
| `metaimage` | [MetaImage volumes][metaimage] | `.mha`, `.mhd` | Yes | No |
| `gifti` | [Surface meshes][gifti] | `.surf.gii` | Yes | Yes |
| `cifti` | [Dense time series, scalar maps and label maps][cifti] | `.dtseries.nii`, `.dscalar.nii`, `.dlabel.nii` | Yes | Yes |

## Build

Install Rust 1.95 or newer, CMake 3.24 or newer, a C compiler and a C++17 compiler.
The build downloads five source archives. For local copies, follow the
[offline build instructions](.github/CONTRIBUTING.md#build-offline).

```sh
cargo build --release
```

## Documentation

`cargo doc --release --no-deps --open`

- [Development guide](.github/CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

[nifti-1]: https://afni.nimh.nih.gov/pub/dist/doc/nifti/NIFTI-1-Abstract.html
[nifti-2]: https://nifti.nimh.nih.gov/nifti-2/
[mgh]: https://surfer.nmr.mgh.harvard.edu/fswiki/FsTutorial/MghFormat
[nrrd]: https://teem.sourceforge.net/nrrd/format.html
[metaimage]: https://insightsoftwareconsortium.github.io/ITKWikiArchive/Wiki/ITK/MetaIO/Documentation/
[cifti]: https://www.nitrc.org/projects/cifti/
[gifti]: https://www.nitrc.org/projects/gifti/

## License

Choose [MIT](LICENSES/MIT.txt) or [Apache 2.0](LICENSES/Apache-2.0.txt) for `neuroimg`.
The [CiftiLib portions](.github/NOTICE.md#ciftilib) also carry the
[Berkeley Software Distribution (BSD) 2-Clause license](LICENSES/BSD-2-Clause.txt).
