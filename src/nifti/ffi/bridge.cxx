// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

#include "bridge_error.h"
#include "Common/BinaryFile.h"
#include "Common/ByteSwapping.h"
#include "Nifti/NiftiHeader.h"
#include <vector>

using namespace cifti;
extern "C" {
int neuroimg_nifti_write(const char *path, int version, int16_t dtype, const int64_t *dims,
                         int dimension_count, const double *spacing, const double *affine,
                         int sform_code, double slope, double intercept, const void *data,
                         int64_t bytes) {
    return catch_exceptions([&] {
        NiftiHeader header;
        header.setDimensions(std::vector<int64_t>(dims, dims + dimension_count));
        header.setDataType(dtype);
        header.setDataScaling(slope, intercept);
        header.setVoxelGeometry(std::vector<double>(spacing, spacing + dimension_count), affine,
                                sform_code);
        BinaryFile output(path, BinaryFile::WRITE_TRUNCATE);
        header.write(output, version, ByteSwapping::isBigEndian());
        output.seek(header.getDataOffset());
        output.write(data, bytes);
        output.close();
    });
}
}
