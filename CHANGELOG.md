# Changelog

## [0.1.1](https://github.com/Tariq-Hattab/neuroimg-rs/compare/v0.1.0...v0.1.1) (2026-12-26)


### Added

* initial implementation of neuroimg ([d8b0916](https://github.com/Tariq-Hattab/neuroimg-rs/commit/d8b09168791232b71ff7d03fcb8e67d0a08e0f37))


### Fixed

* Clippy and CI checks ([cc29f88](https://github.com/Tariq-Hattab/neuroimg-rs/commit/cc29f881cb638a8a26cbf7bb8e50158d010ddd27))

## 0.1.0 (2026-12-26)

### Added

- Detect and read NIfTI-1, NIfTI-2, FreeSurfer (`.mgh`, `.mgz`), Nearly Raw Raster Data
  (`.nrrd`, `.nhdr`) and MetaImage volumes.
- Access stored voxels, scaled values, spatial geometry and header metadata.
- Write NIfTI-1 and NIfTI-2 volumes with optional gzip compression.
- Read and write surface meshes with coordinate transforms and metadata in the
  Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI).
- Read dense Connectivity Informatics Technology Initiative (CIFTI) matrices by row
  or column in versions 1 and 2. Write CIFTI-2 time series, scalar maps and label maps.
