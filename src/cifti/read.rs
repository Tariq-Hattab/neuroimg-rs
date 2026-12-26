// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{DenseCifti, Maps, ffi::CiftiFile, maps::validate_label_keys};
use crate::{Result, error::failed};
use std::path::Path;

impl DenseCifti {
    /// Opens a dense matrix and loads its axes. Matrix values stay on disk.
    ///
    /// The reader accepts versions 1 and 2. If the file name ends in `.gz`, opening
    /// decompresses the whole file once to check it. The reads decompress it again.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed) when:
    ///
    /// - the path is not valid UTF-8, or the file cannot be read as single-file NIfTI
    /// - the file lacks a valid matrix extension, or the extension and the NIfTI header disagree on
    ///   the matrix size
    /// - the matrix values are complex numbers, colors, 1-bit binary values or 128-bit floats
    /// - a map or label name is not valid UTF-8
    /// - a label has the key -2,147,483,648, which CiftiLib reserves
    /// - a label key does not fit in a signed 32-bit integer, or a 32-bit float cannot hold it, as
    ///   with 16,777,217
    /// - the matrix does not have two dimensions with brain models along the rows, as in a
    ///   parcellated file (`.pscalar.nii`)
    /// - the columns are not a series, scalar maps or label maps, as in a dense connectivity file
    ///   (`.dconn.nii`)
    /// - the unit of a series is not a time unit, as with a series in hertz
    /// - the volume matrix or a time of a series is not finite
    /// - the brain models do not cover the rows without gaps
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// assert_eq!((image.rows(), image.columns()), (7, 3));
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    ///
    /// # Time units
    ///
    /// Series times in milliseconds or microseconds are converted to seconds.
    ///
    /// # Messages on standard error
    ///
    /// For some unusual headers, CiftiLib prints a warning to standard error. An example is a data
    /// type that disagrees with the number of bits per value.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let source = CiftiFile::open(path.as_ref())?;
        let axes = source.read_axes()?;
        if let Maps::Labels { tables, .. } = &axes.maps {
            validate_label_keys(tables.iter().flatten().map(|label| label.key))?;
        }
        if axes.rows == 0 || axes.columns == 0 || axes.grayordinates.len() != axes.rows {
            return Err(failed("Invalid CIFTI matrix dimensions"));
        }
        let affine = axes.geometry.volume_affine.iter().flatten().flatten();
        let times = match &axes.maps {
            Maps::Series { start, step, .. } => vec![*start, *step],
            _ => Vec::new(),
        };
        if affine.chain(&times).any(|value| !value.is_finite()) {
            return Err(failed("CIFTI volume matrix or series time is not finite"));
        }
        Ok(Self {
            source,
            rows: axes.rows,
            columns: axes.columns,
            brain_models: axes.brain_models,
            grayordinates: axes.grayordinates,
            geometry: axes.geometry,
            maps: axes.maps,
        })
    }

    /// Calls `f` with the zero-based index and the values of each row, in file order.
    ///
    /// This method reads at most 16 MiB at a time, or one row if a row is larger. Use it for a
    /// matrix that does not fit in memory.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed), converted to `E`, when the file cannot be
    /// read. If `f` returns an error, this method stops and returns that error.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// // The file holds seven rows with three time points.
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// let mut means = Vec::new();
    /// image.for_each_row::<neuroimg::Error>(|_, row| {
    ///     means.push(row.iter().sum::<f32>() / row.len() as f32);
    ///     Ok(())
    /// })?;
    ///
    /// assert_eq!(means, [4.75, 6.0, 7.25, 8.5, 9.75, 11.0, 12.25]);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    ///
    /// # Error type
    ///
    /// `E` can be any error type that converts from [`Error`](crate::Error). If the compiler cannot
    /// infer the type, state it as in the example.
    ///
    /// # Scaling
    ///
    /// The method scales and rounds the values as [`read_rows`](Self::read_rows) does.
    pub fn for_each_row<E: From<crate::Error>>(
        &self,
        mut f: impl FnMut(usize, &[f32]) -> std::result::Result<(), E>,
    ) -> std::result::Result<(), E> {
        let rows_per_read = (16 * 1024 * 1024 / self.columns.saturating_mul(4).max(1)).max(1);
        for start in (0..self.rows).step_by(rows_per_read) {
            let count = rows_per_read.min(self.rows - start);
            let values = self.read_rows(start, count)?;
            for (i, row) in values.chunks_exact(self.columns).enumerate() {
                f(start + i, row)?;
            }
        }
        Ok(())
    }

    /// Reads `count` consecutive rows, starting at row `start`.
    ///
    /// The result is row-major, with [`columns`](Self::columns) values per row.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed) when `count` is 0, the rows end after the
    /// last matrix row or the file cannot be read.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// // Zero-based rows 3 and 4 of a file with three time points.
    /// let values = image.read_rows(3, 2)?;
    /// assert_eq!(values, [-0.25, 8.5, 17.25, 1.0, 9.75, 18.5]);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    ///
    /// # Scaling
    ///
    /// The method applies the slope and intercept of the NIfTI header, unless the slope is 0 or one
    /// of them is not finite. It then rounds each value to a 32-bit float.
    pub fn read_rows(&self, start: usize, count: usize) -> Result<Vec<f32>> {
        if count == 0 || start.checked_add(count).is_none_or(|end| end > self.rows) {
            return Err(failed("CIFTI row interval is out of range"));
        }
        self.source.read_rows(start, count)
    }

    /// Reads one map or time point for all grayordinates, in row order.
    ///
    /// In a file with several columns, this method reads each value separately. To read many
    /// columns, use [`read_rows`](Self::read_rows) or [`for_each_row`](Self::for_each_row).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Failed`](crate::Error::Failed) when `column` is not below
    /// [`columns`](Self::columns) or the file cannot be read.
    ///
    /// # Examples
    ///
    /// ```
    /// use neuroimg::cifti::DenseCifti;
    ///
    /// let image = DenseCifti::open("test_data/reference/series.dtseries.nii")?;
    /// let values = image.read_column(1)?;
    /// assert_eq!(values, [4.75, 6.0, 7.25, 8.5, 9.75, 11.0, 12.25]);
    /// # Ok::<(), neuroimg::Error>(())
    /// ```
    ///
    /// # Scaling
    ///
    /// The method scales and rounds the values as [`read_rows`](Self::read_rows) does.
    pub fn read_column(&self, column: usize) -> Result<Vec<f32>> {
        if column >= self.columns {
            return Err(failed("CIFTI column is out of range"));
        }
        self.source.read_column(column)
    }
}
