# neuroimg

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

## Local dependency

```toml
[dependencies]
neuroimg = { path = "../neuroimg" }
```

## Read a volume

`neuroimg::read` detects the volume format automatically.

```rust
fn main() -> neuroimg::VolumeResult<()> {
    let scan = neuroimg::nifti::read("test_data/vendor/volume/nibabel/example4d.nii.gz")?;
    println!("{:?}", scan.dims);
    assert_eq!(scan.dims, [128, 96, 24, 2]);
    Ok(())
}
```

The first three dimensions give the grid size. The fourth counts time points.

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
