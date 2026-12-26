# Third-party notices

## Libraries

| Component | License or dedication |
| --- | --- |
| [CiftiLib](https://github.com/Washington-University/CiftiLib) | [Berkeley Software Distribution (BSD) 2-Clause](../third-party/LICENSE-CiftiLib-BSD-2-Clause.txt) |
| [Expat](https://libexpat.github.io/) | [MIT](../third-party/LICENSE-Expat-MIT.txt) |
| [gifti_clib](https://github.com/NIFTI-Imaging/gifti_clib) | [Public domain](../third-party/LICENSE-gifti_clib-public-domain.txt) |
| [nifti_clib](https://github.com/NIFTI-Imaging/nifti_clib) | [Public domain](../third-party/LICENSE-nifti_clib-public-domain.txt) |
| [pugixml](https://pugixml.org/) | [MIT](../third-party/LICENSE-pugixml-MIT.txt) |
| [zlib](https://zlib.net/) via [libz-sys](https://crates.io/crates/libz-sys) | [zlib](../third-party/LICENSE-zlib.txt) |
| [libbz2-rs-sys](https://crates.io/crates/libbz2-rs-sys) via [bzip2](https://crates.io/crates/bzip2) | [bzip2-1.0.6](../third-party/LICENSE-bzip2-1.0.6.txt) |

## CiftiLib

Copyright (c) 2014, 2016 Washington University School of Medicine.

The [BSD 2-Clause license](../LICENSES/BSD-2-Clause.txt) covers the CiftiLib portions of these files.

| Adaptation | Files |
| --- | --- |
| Build scripts | [`build/ciftilib.rs`](../build/ciftilib.rs), [`patch.rs`](../build/ciftilib/patch.rs) |
| Strings | [`AString.h`](../build/ciftilib/AString.h), [`AString.cxx`](../build/ciftilib/AString.cxx) |
| Binary files | [`BinaryFile.cxx`](../build/ciftilib/BinaryFile.cxx) |
| Thread synchronization | [`CiftiMutex.h`](../build/ciftilib/CiftiMutex.h) |
| Markup parsing | [`XmlAdapter.h`](../build/ciftilib/XmlAdapter.h), [`XmlAdapter.cxx`](../build/ciftilib/XmlAdapter.cxx) |

`neuroimg` [patches CiftiLib](../build/ciftilib/patch.rs) at build time to avoid dependencies on Qt, Boost and libxml++.

## gifti_clib and nifti_clib

The [gifti_clib patches](../build/gifti.rs) reject incomplete arrays.
The [writer](../build/compile.rs) saves transforms with 17 significant digits to preserve double precision.
Both libraries use [file operations](../build/platform/) that support UTF-8 paths and prevent overwrites.

## Test data

| Source | License and attribution |
| --- | --- |
| [NiBabel](https://github.com/nipy/nibabel) | [MIT](../test_data/licenses/nibabel-copying.txt) |
| [pynrrd](https://github.com/mhe/pynrrd) | [MIT](../test_data/licenses/pynrrd-license.txt) |
| [Insight Toolkit](https://github.com/InsightSoftwareConsortium/ITK) | [Apache 2.0](../test_data/licenses/itk-license.txt) and [attribution](../test_data/licenses/itk-notice.txt) |
| [`dcm_qa`](https://github.com/neurolabusc/dcm_qa) | [BSD 2-Clause](../test_data/licenses/dcm-qa-bsd-2-clause.txt), [image attribution](../test_data/licenses/dcm-qa-image-attribution.txt), [publication](https://pmc.ncbi.nlm.nih.gov/articles/PMC12241320/) |

The [`dcm_qa` scan](../test_data/volume-lock.json) is unmodified.

The [synthetic reference files](../test_data/reference/) are available under [MIT](../LICENSES/MIT.txt) or [Apache 2.0](../LICENSES/Apache-2.0.txt).

## Documentation tools

[hdf5-pure](https://github.com/CramBL/hdf5-pure)
and [vale-llm-slop](https://github.com/Syntaf/vale-llm-slop)
([MIT notices](vale/LICENSE-THIRD-PARTY.txt)).
