# Contributing to neuroimg

You may use artificial intelligence (AI) tools to contribute code, tests and documentation.
AI-assisted contributions must meet the same coding, documentation, testing and licensing standards.
Review the generated work and [run the checks](#run-the-checks) before submitting.

## Format changes

- For bug fixes, include a regression test that fails before the fix.
- Keep module entry files small. Put implementations in child modules and shared voxel types in `volume`.
- Test valid files and malformed input. Check dimensions, voxel values, units and coordinate
  transforms where they apply.
- Verify output with an independent reader. For `nifti::write`, compare voxel values and the affine matrix with NiBabel.
- For third-party volume samples, add the source and license to the [data manifest](../test_data/volume-lock.json).
- Document public behavior, errors and examples in rustdoc.

## Run the checks

Install the [build tools](../README.md#build) and [`gitleaks`](https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1).
In a Git checkout, activate a Python 3.12 virtual environment.

```sh
rustup component add rustfmt clippy
cargo install --locked cargo-deny
python -m pip install clang-format==21.1.7 "reuse[charset-normalizer]==6.3.0"
```

### Before submitting

Enable the pre-commit hook to run Clippy before each commit.

```sh
git config --local core.hooksPath .github/hooks
```

Run the full checks before opening a pull request.

```sh
python scripts/check.py
python scripts/prose_lint.py links
python -m reuse --no-multiprocessing lint
gitleaks git --redact --no-banner --log-opts="--all"
```

`scripts/check.py` runs rustfmt, clang-format, Clippy, tests, rustdoc, cargo-deny and prose checks.
Failure logs are in `tmp/checks-*/`.

### Rust formatting and Clippy

The project uses the default rustfmt settings and treats Clippy warnings as errors.
For standalone runs, set `CLIPPY_CONF_DIR` to the absolute path of `.github/config` so Clippy reads `clippy.toml`.

```sh
cargo fmt --all --check
cargo clippy --release --locked --all-targets -- -D warnings
```

For C and C++ files, pass `--style=file:.github/config/.clang-format` to clang-format.

## Test external files

The default suite skips both tests.

For comparisons with independent readers, set `NEUROIMG_TEST_DATA` to the directory containing
the test files and [`manifest.json`](../tests/external_data.rs).

```sh
cargo test --release --test external_data -- --ignored
```

For the CiftiLib test, set `NEUROIMG_CIFTI_REFERENCE` to the path of
[`ones.dscalar.nii`][cifti-reference]. The test checks the matrix dimensions, brain models and column length.

```sh
cargo test --release --test read_write -- --ignored
```

[cifti-reference]: https://github.com/Washington-University/CiftiLib/blob/33dacaa08c7bc1af1b2cb82eb97356e421d02880/example/data/ones.dscalar.nii

## Build offline

> **Note**
> Cargo's `--offline` flag does not stop CMake downloads.

Save the [pinned archives](../build/dependencies.cmake) as
`ciftilib.tar`, `expat.tar`, `gifti-clib.tar`, `nifti-clib.tar` and `pugixml.tar`.
Set `NEUROIMG_ARCHIVE_DIR` to their directory's absolute path.

```sh
cargo build --release --locked --offline
```

## Submit a change

Use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) for commits and pull request titles, for example
`fix(nrrd): accept a header without comments`.
Limit the subject to 72 characters and body lines to 100.
Release Please groups changes in the [changelog](../CHANGELOG.md) by
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) category.

Contributions are dual-licensed under [MIT](../LICENSES/MIT.txt) and [Apache 2.0](../LICENSES/Apache-2.0.txt).
Preserve upstream copyright and license notices.
