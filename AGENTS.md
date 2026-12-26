# neuroimg agent instructions

## Code

- Keep `neuroimg` a standalone Cargo library with no application dependencies.
- Organize readers, writers and bindings by file format. Keep each format's bindings under its own `ffi/` directory.
- Use `name.rs` for module documentation, declarations and re-exports. Put implementations in `name/`.
- Share voxel types and geometry in `volume`. Keep file access, detection and decoding utilities in `io`.
- Preserve metadata, units and coordinate conventions. Use maintained libraries for file operations.

## Documentation

- Follow [.github/CONTRIBUTING.md](.github/CONTRIBUTING.md) and the writing rules in `.github/vale/`.
- Document public contracts in rustdoc. Explain safety requirements and format quirks in comments. Omit narration of code.
- Keep local paths, development notes and validation reports in the ignored `todo/` folder.
- Follow the Rust license header in `src/lib.rs`. In Python, put the copyright, contributor and license fields under `License:` just before the closing triple quotes of the module documentation.
- Record license metadata for new data in `REUSE.toml`.

## Verification

- Run `python scripts/check.py` for formatting, Clippy, tests, rustdoc, dependency checks and prose lint.
- Run `python scripts/prose_lint.py links`. Check license coverage with `python -m reuse --no-multiprocessing lint` in a Git checkout.
- Fix findings without disabling checks. Verify output with independent readers and test malformed inputs.
