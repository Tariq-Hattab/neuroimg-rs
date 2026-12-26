// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

// build/ciftilib/patch.rs inserts this text into the NiftiHeader class of CiftiLib. That class has
// no setter for spacing, and its setSForm accepts only a float matrix.

void setVoxelGeometry(const std::vector<double> &spacing, const double *affine, int sform_code) {
    // With no qform, readers take the coordinates from the sform. A null affine leaves both codes
    // at 0, which states that the volume has no orientation.
    m_header.qform_code = 0;
    m_header.sform_code = affine ? sform_code : 0;
    for (size_t i = 0; i < spacing.size(); ++i)
        m_header.pixdim[i + 1] = spacing[i];
    for (int i = 0; affine && i < 4; ++i) {
        m_header.srow_x[i] = affine[i];
        m_header.srow_y[i] = affine[4 + i];
        m_header.srow_z[i] = affine[8 + i];
    }
}
