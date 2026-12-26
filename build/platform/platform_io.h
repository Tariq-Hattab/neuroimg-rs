// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

// File functions for the C and C++ image libraries. build.rs makes the C libraries call them.
// They accept UTF-8 paths, and on Windows also paths longer than 259 characters.

#pragma once
#include <stdio.h>
#include <zlib.h>
#ifdef __cplusplus
extern "C" {
#endif
// Clears the write error of this thread.
void neuroimg_reset_write_status(void);
// Returns the errno value of the last failed create, stream error or failed close on this thread,
// or 0.
int neuroimg_last_write_error(void);
// Records a failed write that stdio did not see.
void neuroimg_record_write_error(void);
// Closes a stream like fclose, and also reports an earlier read or write that failed.
int neuroimg_checked_fclose(FILE *stream);
// Opens a file descriptor like open, or returns -1 and sets errno.
int neuroimg_utf8_open(const char *filename, int flags, int permissions);
// Opens a stream like fopen, but a mode that starts with 'w' fails if the file exists.
FILE *neuroimg_utf8_fopen(const char *filename, const char *mode);
// Opens a gzip stream for reading. Other modes fail.
gzFile neuroimg_utf8_gzopen(const char *filename, const char *mode);
#ifdef __cplusplus
}
#endif
