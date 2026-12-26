// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

// build/ciftilib/patch.rs appends this text to CiftiFile.cxx and adds the declarations.

#include <algorithm>

void CiftiFile::getRows(float *output, int64_t start, int64_t count) const {
    const auto *disk = dynamic_cast<const CiftiOnDiskImpl *>(m_readingImpl.get());
    if (!disk || m_dims.size() != 2)
        throw CiftiException("Expected an open two-dimensional CIFTI file");
    disk->getRows(output, start, count);
}

void NiftiIO::readRows(float *output, int64_t start, int64_t count) {
    // CiftiOnDiskImpl accepts only files with one component per element and length 1 for the first
    // four axes. The two matrix dimensions then have index 4 and 5. For a version 1 file, it swaps
    // them into this order.
    const int64_t width = m_dims.at(4);
    const int64_t rows = m_dims.at(5);
    if (width <= 0 || start < 0 || count <= 0 || start > rows || count > rows - start)
        throw CiftiException("CIFTI row interval is out of range");
    const int64_t offset = m_header.getDataOffset();
    const int64_t bytes = numBytesPerElem();
    if (offset < 0 ||
        start + count > (std::numeric_limits<int64_t>::max() - offset) / bytes / width)
        throw CiftiException("CIFTI read offset overflow");

    // Read at most 1 MiB at a time. The conversion buffer then stays small when the caller requests
    // a whole matrix or a wide row.
    constexpr int64_t blockBytes = 1024 * 1024;
    int64_t first = start * width;
    int64_t remaining = count * width;
    while (remaining > 0) {
        const int64_t length = std::min(remaining, blockBytes / bytes);
        readElements(output, first, length, false);
        output += length;
        first += length;
        remaining -= length;
    }
}
