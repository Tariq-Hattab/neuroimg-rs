// SPDX-FileCopyrightText: 2014 Washington University School of Medicine
// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

use crate::source::{read_text, replace_once, write_text};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Copies a source folder and replaces the Boost and libxml++ names in its C++ files.
fn copy_source(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).expect("Create native build directory");
    for entry in fs::read_dir(source).expect("Read downloaded CiftiLib sources") {
        let entry = entry.expect("Read source entry");
        let target = destination.join(entry.file_name());
        if entry.file_type().expect("Read source type").is_dir() {
            copy_source(&entry.path(), &target);
        } else {
            let bytes = fs::read(entry.path()).expect("Read downloaded CiftiLib source");
            if target.extension().is_some_and(|e| e == "h" || e == "cxx") {
                // CiftiLib uses Boost for shared pointers and paths. C++17 supplies both.
                // The adapters in build/ciftilib match the code that the libxml++ flag selects.
                let text = String::from_utf8(bytes)
                    .expect("Native sources use UTF-8")
                    .replace("\"boost/shared_ptr.hpp\"", "<memory>")
                    .replace("\"boost/filesystem.hpp\"", "<filesystem>")
                    .replace("boost::shared_ptr", "std::shared_ptr")
                    .replace("using namespace boost;", "")
                    .replace("using boost::shared_ptr;", "using std::shared_ptr;")
                    .replace("#ifdef CIFTILIB_USE_XMLPP", "#ifdef CIFTILIB_USE_PUGIXML");
                write_text(&target, &text);
            } else {
                fs::write(target, bytes).expect("Write native source");
            }
        }
    }
}
/// Reads a copied source file and panics unless it contains every expected text.
fn read_source(path: &Path, expected: &[&str]) -> String {
    let source = read_text(path);
    for pattern in expected {
        assert!(
            source.contains(pattern),
            "Upstream source changed: {} does not contain {pattern}",
            path.display()
        );
    }
    source
}

/// Replaces texts that must each occur once in a copied source file.
fn patch_file(path: &Path, replacements: &[(&str, &str)]) {
    let mut source = read_text(path);
    for (upstream, replacement) in replacements {
        source = replace_once(&source, upstream, replacement);
    }
    write_text(path, &source);
}

/// Rejects numbers that do not fit in the type of the variable that stores them.
fn patch_number_ranges(cifti: &Path) {
    patch_file(
        &cifti.join("CiftiSeriesMap.cxx"),
        &[(
            "int exponent = AString_toInt(myAttrs.mandatoryVals[2], ok);",
            "int exponent = AString_toIntWithin(myAttrs.mandatoryVals[2], ok, INT32_MAX);",
        )],
    );
    patch_file(
        &cifti.join("VolumeSpace.cxx"),
        &[(
            "int exponent = AString_toInt(transAttrsRes.mandatoryVals[0], ok);",
            // `exponent + 3` must also fit.
            "int exponent = AString_toIntWithin(transAttrsRes.mandatoryVals[0], ok, INT32_MAX - 3);",
        )],
    );
    patch_file(
        &cifti.join("CiftiVersion.cxx"),
        &[
            (
                "(int16_t)AString_toInt(versionString, ok)",
                "(int16_t)AString_toIntWithin(versionString, ok, INT16_MAX)",
            ),
            (
                "(int16_t)AString_toInt(versionString.substr(0, result), ok)",
                "(int16_t)AString_toIntWithin(versionString.substr(0, result), ok, INT16_MAX)",
            ),
            (
                "(int16_t)AString_toInt(versionString.substr(result + 1), ok)",
                "(int16_t)AString_toIntWithin(versionString.substr(result + 1), ok, INT16_MAX)",
            ),
        ],
    );
    // The upstream reader allocates one entry for each dimension up to this number. The format
    // allows at most three dimensions.
    let file = cifti.join("CiftiXML.cxx");
    let dimension = "int parsed = AString_toInt(values[i], ok);";
    let text = read_text(&file);
    assert_eq!(
        text.matches(dimension).count(),
        2,
        "CIFTI dimension reader changed"
    );
    let bounded = "int parsed = AString_toIntWithin(values[i], ok, 2);";
    write_text(&file, &text.replace(dimension, bounded));
}

/// Stores the matrix row of each listed vertex in a hash table.
///
/// The upstream table has an entry for every vertex of the surface. A small file can state a surface
/// size that needs more memory than the computer has.
fn patch_vertex_lookups(cifti: &Path) {
    let table = (
        "std::vector<int64_t> m_nodeToIndexLookup;",
        "std::unordered_map<int64_t, int64_t> m_nodeToIndexLookup;",
    );
    let include = ("#include <map>", "#include <map>\n#include <unordered_map>");
    patch_file(&cifti.join("CiftiBrainModelsMap.h"), &[include, table]);
    patch_file(
        &cifti.join("CiftiBrainModelsMap.cxx"),
        &[
            (
                "    vector<bool> used(m_surfaceNumberOfNodes, false);
    m_nodeToIndexLookup = vector<int64_t>(m_surfaceNumberOfNodes, -1);//reset all to -1 to start",
                "    m_nodeToIndexLookup.clear();",
            ),
            (
                "        if (used[m_nodeIndices[i]])",
                "        if (!m_nodeToIndexLookup.emplace(m_nodeIndices[i], start + i).second)",
            ),
            (
                "        used[m_nodeIndices[i]] = true;
        m_nodeToIndexLookup[m_nodeIndices[i]] = start + i;
",
                "",
            ),
            (
                "    CiftiAssertVectorIndex(myModel.m_nodeToIndexLookup, node);
    return myModel.m_nodeToIndexLookup[node];",
                "    auto found = myModel.m_nodeToIndexLookup.find(node);
    return found == myModel.m_nodeToIndexLookup.end() ? -1 : found->second;",
            ),
        ],
    );
    let table = (
        "std::vector<int64_t> m_lookup;",
        "std::unordered_map<int64_t, int64_t> m_lookup;",
    );
    patch_file(&cifti.join("CiftiParcelsMap.h"), &[include, table]);
    patch_file(
        &cifti.join("CiftiParcelsMap.cxx"),
        &[
            (
                "info->second.m_lookup[*iter2] != -1",
                "info->second.m_lookup.count(*iter2) != 0",
            ),
            (
                "            CiftiAssertVectorIndex(info->second.m_lookup, *iter2);\n",
                "",
            ),
            ("    tempInfo.m_lookup.resize(numberOfNodes, -1);\n", ""),
            (
                "    CiftiAssertVectorIndex(test->second.m_lookup, node);
    return test->second.m_lookup[node];",
                "    auto found = test->second.m_lookup.find(node);
    return found == test->second.m_lookup.end() ? -1 : found->second;",
            ),
        ],
    );
}

/// Adds `CiftiFile::getRows`, which reads several matrix rows at once.
///
/// Splits `NiftiIO::readData` after it converts its indices to an element range.
/// The upstream reader and the row reader then share the offset, short-read and conversion code.
fn patch_in_row_reads(source: &Path) {
    let file = source.join("NiftiIO.h");
    let private = "        int numBytesPerElem();";
    let public = "        void openRead(const AString& filename);";
    let lock = "        CiftiMutexLocker locked(&m_mutex);";
    let text = read_source(
        &file,
        &[
            private,
            public,
            "m_scratch.resize(numElems * numBytesPerElem());",
        ],
    );
    let (read, _) = text
        .split_once("void NiftiIO::writeData(")
        .expect("NIfTI writer changed");
    assert_eq!(read.matches(lock).count(), 1, "NIfTI reader changed");
    let range =
        "void readElements(T* dataOut, int64_t numSkip, int64_t numElems, bool tolerateShortRead);";
    let rows = "void readRows(float* output, int64_t start, int64_t count);";
    let split = format!(
        "        readElements(dataOut, numSkip, numElems, tolerateShortRead);
    }}

    template<typename T>
    void NiftiIO::readElements(T* dataOut, int64_t numSkip, int64_t numElems, bool tolerateShortRead)
    {{
{lock}"
    );
    let text = text
        .replace(
            private,
            &format!("        template<typename T>\n        {range}\n{private}"),
        )
        .replace(public, &format!("{public}\n        {rows}"))
        .replacen(lock, &split, 1);
    write_text(&file, &text);

    let file = source.join("CiftiFile.h");
    let method = "        void getRows(float* output, int64_t start, int64_t count) const";
    let anchor = "        bool isInMemory() const;";
    let text = read_source(&file, &[anchor]).replace(anchor, &format!("{anchor}\n{method};"));
    write_text(&file, &text);

    let file = source.join("CiftiFile.cxx");
    let anchor = "        AString getFilename() const { return m_nifti.getFilename(); }";
    let text = read_source(&file, &[anchor]).replace(
        anchor,
        &format!("{anchor}\n{method} {{ m_nifti.readRows(output, start, count); }}"),
    );
    let extension = include_str!("read_rows.inc");
    write_text(&file, &format!("{text}\n{extension}"));
}

/// Copies CiftiLib into `out/ciftilib`, applies the patches of this crate and returns that folder.
pub fn write_patched_sources(root: &Path, upstream: &Path, out: &Path) -> PathBuf {
    let source = out.join("ciftilib");
    copy_source(&upstream.join("ciftilib/src"), &source);

    for name in [
        "AString.h",
        "AString.cxx",
        "XmlAdapter.h",
        "XmlAdapter.cxx",
        "CiftiMutex.h",
        "BinaryFile.cxx",
    ] {
        fs::copy(
            root.join("build/ciftilib").join(name),
            source.join("Common").join(name),
        )
        .expect("Copy native platform adapter");
    }

    // CiftiXML.cxx calls std::find without an include of <algorithm>.
    let file = source.join("Cifti/CiftiXML.cxx");
    let text = read_source(&file, &["find(text.begin(), text.end(),"]);
    write_text(&file, &format!("#include <algorithm>\n{text}"));

    // The upstream default constructor leaves `m_curMode` uninitialized.
    let file = source.join("Common/BinaryFile.h");
    let text = read_source(&file, &["BinaryFile() { }"])
        .replace("BinaryFile() { }", "BinaryFile() : m_curMode(NONE) { }");
    write_text(&file, &text);

    // Windows decodes a narrow path with the system code page, and its `native()` text is wide.
    // `u8path` and `u8string` keep every path in UTF-8.
    let file = source.join("CiftiFile.cxx");
    let text = read_source(
        &file,
        &[
            "filesystem::absolute(AString_to_std_string(mypath)).native()",
            "string temp = AString_to_std_string(mypath);",
            "filesystem::canonical(temp).native()",
        ],
    )
    .replace(
        "filesystem::absolute(AString_to_std_string(mypath)).native()",
        "filesystem::absolute(filesystem::u8path(mypath)).u8string()",
    )
    .replace(
        "string temp = AString_to_std_string(mypath);",
        "filesystem::path temp = filesystem::u8path(mypath);",
    )
    .replace(
        "filesystem::canonical(temp).native()",
        "filesystem::canonical(temp).u8string()",
    );
    write_text(&file, &text);

    // CiftiLib reads a 128-bit float as `long double`. Its size and format depend on the compiler.
    let file = source.join("CiftiFile.cxx");
    let anchor = "    const NiftiHeader& myHeader = m_nifti.getHeader();\n    int numExts";
    let check = "    if (m_nifti.getHeader().getDataType() == NIFTI_TYPE_FLOAT128) \
                 throw CiftiException(\"128-bit floats are not supported in '\" + filename + \"'\");";
    let text = read_source(&file, &[anchor]).replace(anchor, &format!("{check}\n{anchor}"));
    write_text(&file, &text);

    // The size check multiplies the dimensions and the size of an element, which can overflow.
    // An element has at most 16 bytes, so the limit divided by 32 keeps the size in bytes in range.
    let file = source.join("NiftiIO.cxx");
    patch_file(
        &file,
        &[(
            "if (filesize >= 0 && filesize < m_header.getDataOffset() + numBytesPerElem() * elemCount)",
            "const int64_t offset = m_header.getDataOffset();
    if (filesize >= 0 && (offset < 0 || offset > filesize ||
                          numBytesPerElem() * elemCount > filesize - offset))",
        )],
    );
    let product = "        elemCount *= m_dims[i];";
    let checked = "        if (m_dims[i] > 0 && \
                   elemCount > std::numeric_limits<int64_t>::max() / 32 / m_dims[i])
        {
            throw CiftiException(\"nifti file is truncated: \" + filename);
        }";
    let text = read_source(&file, &[product]).replace(product, &format!("{checked}\n{product}"));
    write_text(&file, &format!("#include <limits>\n{text}"));

    // The reader reserves memory for a header extension before it reads the extension. An extension
    // that ends after the file is not read.
    patch_file(
        &source.join("Nifti/NiftiHeader.cxx"),
        &[(
            "esize + extStart > m_header.vox_offset)",
            "esize + extStart > m_header.vox_offset || esize + extStart > inFile.size())",
        )],
    );
    patch_number_ranges(&source.join("Cifti"));
    patch_vertex_lookups(&source.join("Cifti"));

    // `getColumn` and `setColumn` use one file call per value. The column of a one-map file is
    // contiguous, so these patches read or write it with one call.
    let file = source.join("CiftiFile.cxx");
    let text = read_text(&file);
    let read = "    vector<int64_t> indexSelect(2);\n    indexSelect[0] = index;";
    assert_eq!(text.matches(read).count(), 2, "CIFTI column API changed");
    let text = text.replace(read, "__NEUROIMG_COLUMN_OPERATION__");
    let mut adapted = String::new();
    for (count, part) in text.split("__NEUROIMG_COLUMN_OPERATION__").enumerate() {
        if count > 0 {
            let operation = if count == 1 {
                "m_nifti.readData(dataOut, static_cast<int>(m_nifti.getDimensions().size()), {});"
            } else {
                "m_nifti.writeData(dataIn, static_cast<int>(m_nifti.getDimensions().size()), {});"
            };
            adapted.push_str(&format!(
                "    if (m_xml.getDimensionLength(CiftiXML::ALONG_ROW) == 1) {{ {operation} return; }}\n{read}"
            ));
        }
        adapted.push_str(part);
    }
    write_text(&file, &adapted);
    patch_in_row_reads(&source);

    // CiftiLib stores the series start and step as float, which rounds the values in the file.
    let file = source.join("Cifti/CiftiSeriesMap.h");
    let text = read_source(
        &file,
        &[
            "float getStart()",
            "float getStep()",
            "const float& start",
            "const float& step",
            "float m_start, m_step",
        ],
    )
    .replace("float getStart()", "double getStart()")
    .replace("float getStep()", "double getStep()")
    .replace("const float& start", "const double& start")
    .replace("const float& step", "const double& step")
    .replace("float m_start, m_step", "double m_start, m_step");
    write_text(&file, &text);
    let file = source.join("Cifti/CiftiSeriesMap.cxx");
    let text = read_source(&file, &["AString_toFloat", "float", "0.001f", "0.000001f"])
        .replace("AString_toFloat", "AString_toDouble")
        .replace("float", "double")
        .replace("0.001f", "0.001")
        .replace("0.000001f", "0.000001");
    write_text(&file, &text);

    // LabelTable adds the label `???` for key 0 to every table, so a table without key 0 gains one.
    let file = source.join("Cifti/LabelTable.cxx");
    let text = read_text(&file);
    let automatic = "    Label gl(0, \"???\", 1.0, 1.0, 1.0, 0.0);\n    this->addLabel(&gl);";
    assert!(
        text.contains(automatic),
        "Default label implementation changed"
    );
    let text = text.replace(automatic, "");

    // `addLabel` merges labels with the same name, which drops the key of one label.
    let by_name = "int32_t key = this->getLabelKeyFromName(glIn->getName());";
    // `setLabel` gives a label with the reserved key another key.
    let set_label = "                   const float alpha)
{
    LABELS_MAP_ITERATOR iter = this->labelsMap.find(key);";
    // The key can have more than 32 bits in the file.
    let read_key = "key = AString_toInt(myAttrs.mandatoryVals[0], ok);";
    for pattern in [by_name, set_label, read_key] {
        assert_eq!(text.matches(pattern).count(), 1, "Label table changed");
    }
    let text = text
        .replace(
            by_name,
            "int32_t key = Label::getInvalidLabelKey();
    if (glIn->getKey() == key) key = this->getLabelKeyFromName(glIn->getName());",
        )
        .replace(
            read_key,
            "const int64_t wideKey = AString_toInt(myAttrs.mandatoryVals[0], ok);
                    key = (int)wideKey;
                    if (ok && key != wideKey) throw CiftiException(\"Label key \" + myAttrs.mandatoryVals[0] + \" needs more than 32 bits\");",
        )
        .replace(
            set_label,
            "                   const float alpha)
{
    if (key == Label::getInvalidLabelKey()) throw CiftiException(\"Label key -2147483648 is reserved\");
    LABELS_MAP_ITERATOR iter = this->labelsMap.find(key);",
        );
    write_text(&file, &text);

    // NiftiHeader has no setter for spacing, and `setSForm` rounds the affine to float.
    let file = source.join("Nifti/NiftiHeader.h");
    let text = read_text(&file);
    let anchor = "        void setTimeStep(const double& seconds);";
    assert!(text.contains(anchor), "NIfTI header API changed");
    let extension = include_str!("volume_geometry.inc");
    let text = text.replace(anchor, &format!("{anchor}\n{extension}"));
    write_text(&file, &text);

    source
}
