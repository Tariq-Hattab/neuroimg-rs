// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::{
    ciftilib,
    gifti::{patch_compiler_warnings, patch_data_decoding, patch_file_reader},
    source::{read_text, replace_once, write_text},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const FORMAT_BRIDGES: [&str; 3] = [
    "src/cifti/ffi/bridge.cxx",
    "src/gifti/ffi/bridge.cxx",
    "src/nifti/ffi/bridge.cxx",
];

pub(crate) fn run() {
    // docs.rs builds only the documentation, without network access or linking.
    println!("cargo:rerun-if-env-changed=DOCS_RS");
    if env::var_os("DOCS_RS").is_some() {
        return;
    }
    // The bridge folders also contain Rust modules that Cargo already tracks.
    for path in FORMAT_BRIDGES.into_iter().chain([
        "build/ciftilib",
        "build/platform",
        "src/gifti/ffi/data_text.h",
    ]) {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-changed=build/dependencies.cmake");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));

    println!("cargo:rerun-if-env-changed=NEUROIMG_ARCHIVE_DIR");
    if let Some(directory) = env::var_os("NEUROIMG_ARCHIVE_DIR") {
        let directory = PathBuf::from(directory);
        assert!(
            directory.is_absolute(),
            "NEUROIMG_ARCHIVE_DIR must be absolute"
        );
        println!("cargo:rerun-if-changed={}", directory.display());
    }
    let upstream = out.join("upstream");
    let fetched = std::process::Command::new("cmake")
        .arg(format!("-DNEUROIMG_DEPENDENCIES={}", upstream.display()))
        .arg("-P")
        .arg(root.join("build/dependencies.cmake"))
        .current_dir(&out)
        .status()
        .expect("CMake 3.24 or newer is required to fetch image-library dependencies");
    assert!(
        fetched.success(),
        "CMake could not prepare the C and C++ sources. Its output states the cause"
    );
    let source = ciftilib::write_patched_sources(&root, &upstream, &out);

    let z_include = env::var_os("DEP_Z_INCLUDE").expect("libz-sys supplies zlib headers");

    // On Windows, a debug build needs the debug C runtime, which Rust does not link.
    let target_features = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
    let static_runtime = target_features.split(',').any(|name| name == "crt-static");
    let expat = cmake::Config::new(upstream.join("expat/expat"))
        .profile("Release")
        .define("EXPAT_SHARED_LIBS", "OFF")
        .define("EXPAT_BUILD_TOOLS", "OFF")
        .define("EXPAT_BUILD_EXAMPLES", "OFF")
        .define("EXPAT_BUILD_TESTS", "OFF")
        .define("EXPAT_BUILD_DOCS", "OFF")
        .define("EXPAT_BUILD_FUZZERS", "OFF")
        .define(
            "EXPAT_MSVC_STATIC_CRT",
            if static_runtime { "ON" } else { "OFF" },
        )
        // Fedora and similar systems install in `lib64` by default.
        .define("CMAKE_INSTALL_LIBDIR", "lib")
        .build();

    let mut c_build = cc::Build::new();
    c_build
        .include(root.join("build/platform"))
        .include(root.join("src/gifti/ffi"))
        .include(upstream.join("nifti-clib/nifti2"))
        .include(upstream.join("nifti-clib/znzlib"))
        .include(upstream.join("gifti-clib"))
        .include(expat.join("include"))
        .define("HAVE_ZLIB", None)
        .define("XML_STATIC", None);
    for include in env::split_paths(&z_include) {
        c_build.include(include);
    }
    for name in [
        "nifti-clib/znzlib/znzlib.c",
        "nifti-clib/nifti2/nifti2_io.c",
        "gifti-clib/gifti_io.c",
        "gifti-clib/gifti_xml.c",
    ] {
        let mut original = read_text(&upstream.join(name));
        if name == "gifti-clib/gifti_xml.c" {
            // The upstream format keeps six decimals. A double needs 17 significant digits
            // (`DBL_DECIMAL_DIG` in float.h).
            original = replace_once(
                &original,
                "fprintf(fp, \"%f \", data[c]);",
                "fprintf(fp, \"%.17g \", data[c]);",
            );
            // Ignore filenames on inline arrays, and never open an external file.
            original = replace_once(
                &original,
                "(void)gifti_read_extern_DA_data(da);",
                "{ if (da->encoding == GIFTI_ENCODING_EXTBIN) return 1; }",
            );
            // The upstream writer ignores an array that it could not compress.
            original = replace_once(
                &original,
                "    ewrite_data(xd, da, fp);\n",
                "    if( ewrite_data(xd, da, fp) ) neuroimg_record_write_error();\n",
            );
            original = patch_compiler_warnings(&original);
            original = patch_file_reader(&patch_data_decoding(&original));
        }
        if name == "gifti-clib/gifti_io.c" {
            // A damaged array has no data to put in row order.
            original = replace_once(
                &original,
                "if( da->nvals == 0 ) return 0;",
                "if( da->nvals == 0 || !da->data ) return 0;",
            );
        }
        // Send file calls through platform_io.c. It accepts UTF-8 paths, records write errors and
        // makes `fopen` fail for an output that exists.
        let patched = format!(
            "#include \"platform_io.h\"\n{}",
            original
                .replace("fopen(", "neuroimg_utf8_fopen(")
                .replace("fopen (", "neuroimg_utf8_fopen (")
                .replace("gzopen(", "neuroimg_utf8_gzopen(")
                .replace("fclose(", "neuroimg_checked_fclose(")
                .replace("fclose (", "neuroimg_checked_fclose (")
        );
        let destination = out.join(Path::new(name).file_name().expect("C source filename"));
        write_text(&destination, &patched);
        c_build.file(destination);
    }
    c_build.file(root.join("build/platform/platform_io.c"));
    c_build.cargo_metadata(false).compile("neuroimg_c");

    let mut cxx_build = cc::Build::new();
    cxx_build
        .cpp(true)
        .std("c++17")
        .define("CIFTILIB_USE_PUGIXML", None)
        .define("XML_STATIC", None)
        // On Windows, zlib has 32-bit file offsets without this setting.
        .define("_FILE_OFFSET_BITS", "64")
        .include(&source)
        .include(root.join("build/platform"))
        .include(upstream.join("pugixml/src"))
        .include(expat.join("include"))
        .include(upstream.join("nifti-clib/nifti2"))
        .include(upstream.join("nifti-clib/znzlib"))
        .include(upstream.join("gifti-clib"));
    for include in env::split_paths(&z_include) {
        cxx_build.include(include);
    }
    for dir in ["", "Cifti", "Common", "Nifti"] {
        let mut files: Vec<_> = fs::read_dir(source.join(dir))
            .expect("Read CIFTI source directory")
            .map(|file| file.expect("Read source path").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "cxx"))
            .collect();
        files.sort();
        for path in files {
            cxx_build.file(path);
        }
    }
    cxx_build
        .file(upstream.join("pugixml/src/pugixml.cpp"))
        .files(FORMAT_BRIDGES.map(|path| root.join(path)))
        .file(root.join("build/platform/bridge_error.cxx"));
    if env::var("TARGET")
        .expect("Cargo sets TARGET")
        .contains("msvc")
    {
        cxx_build.flag("/EHsc");
    }
    cxx_build.compile("neuroimg_cxx");

    // Unix linkers need each library after the code that uses it.
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=neuroimg_c");
    println!(
        "cargo:rustc-link-search=native={}",
        expat.join("lib").display()
    );
    // Expat builds the library name from the platform, the build type and the C runtime.
    // Examples are libexpat.a and libexpatMD.lib, so a fixed name fails to link on some platforms.
    let libraries: Vec<_> = fs::read_dir(expat.join("lib"))
        .expect("Read Expat libraries")
        .map(|x| x.expect("Read Expat library entry").path())
        .filter(|x| x.extension().is_some_and(|e| e == "lib" || e == "a"))
        .collect();
    let library = libraries
        .iter()
        .find(|p| {
            p.file_stem()
                .expect("Library name")
                .to_string_lossy()
                .contains("expat")
        })
        .expect("Expat static library");
    let library_name = library
        .file_stem()
        .expect("Expat library name")
        .to_string_lossy();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").expect("Cargo sets target environment");
    let target_family = env::var("CARGO_CFG_TARGET_FAMILY").expect("Cargo sets target family");
    // Microsoft Visual C++ (MSVC) links a library by its file name. Other toolchains add the `lib`
    // prefix themselves.
    let expat_link_name = if target_env == "msvc" {
        library_name.as_ref()
    } else {
        library_name.strip_prefix("lib").unwrap_or(&library_name)
    };
    println!("cargo:rustc-link-lib=static={expat_link_name}");
    if target_family == "unix" {
        println!("cargo:rustc-link-lib=m");
    }
}
