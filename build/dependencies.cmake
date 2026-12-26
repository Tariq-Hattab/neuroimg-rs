# SPDX-FileCopyrightText: 2026 Tariq Hattab
# SPDX-FileContributor: Tariq Hattab
# SPDX-License-Identifier: MIT OR Apache-2.0

# Downloads the pinned C and C++ sources and checks their SHA-256 hashes.
# build.rs runs this script with cmake -P.

cmake_minimum_required(VERSION 3.24)
# With `CMP0168` (CMake 3.30), FetchContent downloads directly and needs no nested build.
if(POLICY CMP0168)
    cmake_policy(SET CMP0168 NEW)
endif()

if(NOT DEFINED NEUROIMG_DEPENDENCIES)
    message(FATAL_ERROR "Set NEUROIMG_DEPENDENCIES to the folder that receives the downloaded sources")
endif()
file(TO_CMAKE_PATH "${NEUROIMG_DEPENDENCIES}" NEUROIMG_DEPENDENCIES)
include(FetchContent)

# Local builds use the same archive hashes as network builds.
function(neuroimg_source name url digest)
    if(DEFINED ENV{NEUROIMG_ARCHIVE_DIR})
        file(TO_CMAKE_PATH "$ENV{NEUROIMG_ARCHIVE_DIR}" cache)
        set(url "${cache}/${name}.tar")
        if(NOT IS_ABSOLUTE "${url}" OR NOT EXISTS "${url}")
            message(FATAL_ERROR "Missing local archive: ${url}")
        endif()
    endif()
    FetchContent_Populate(${name}
        URL "${url}"
        URL_HASH "SHA256=${digest}"
        SOURCE_DIR "${NEUROIMG_DEPENDENCIES}/${name}"
        BINARY_DIR "${NEUROIMG_DEPENDENCIES}/${name}-build"
        SUBBUILD_DIR "${NEUROIMG_DEPENDENCIES}/${name}-subbuild"
        DOWNLOAD_EXTRACT_TIMESTAMP TRUE
        TLS_VERIFY TRUE
    )
endfunction()

neuroimg_source(ciftilib
    "https://api.github.com/repos/Washington-University/CiftiLib/tarball/33dacaa08c7bc1af1b2cb82eb97356e421d02880"
    "8d47dffe00cf46ef00601e25258397262b338ce92dbce3ae8ad0afb7621733d1"
)

neuroimg_source(pugixml
    "https://api.github.com/repos/zeux/pugixml/tarball/v1.15"
    "6dbb47cf1d890ed2eb98d7cf3a0ebb5e52c607e65c6408c7209d393fa17d1186"
)

neuroimg_source(nifti-clib
    "https://api.github.com/repos/NIFTI-Imaging/nifti_clib/tarball/v3.0.1"
    "e06dac8b4aa3b4c2116b2f030f5087962def003331c76395f54237179d9063bc"
)

neuroimg_source(gifti-clib
    "https://api.github.com/repos/NIFTI-Imaging/gifti_clib/tarball/d3e873d"
    "f224b5841bafc2e78b7fe1d3ea732db720f5a4c15b0c1d9652df8ab2ade4756f"
)

neuroimg_source(expat
    "https://api.github.com/repos/libexpat/libexpat/tarball/R_2_11_0"
    "50eaa5e725ae5d913fd13f5845c56dbef56c79a9cd5e762e0112970711950448"
)
