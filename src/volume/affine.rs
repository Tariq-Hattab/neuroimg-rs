// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

/// Checks that the matrix is a finite and invertible affine transform.
pub(crate) fn validate_affine(matrix: &[[f64; 4]; 4]) -> crate::Result<()> {
    if matrix.iter().flatten().any(|v| !v.is_finite()) || matrix[3] != [0., 0., 0., 1.] {
        return Err(crate::error::failed(
            "Volume geometry must be a finite affine matrix",
        ));
    }
    let a = matrix;
    let determinant = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    if determinant == 0. || !determinant.is_finite() {
        return Err(crate::error::failed("Volume geometry must be invertible"));
    }
    Ok(())
}
