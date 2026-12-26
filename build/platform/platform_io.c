// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

#include "platform_io.h"
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#ifndef _WIN32
#include <unistd.h>
#endif
#ifdef _WIN32
#include <io.h>
#include <sys/stat.h>
#include <windows.h>
// Returns a copy that the caller frees, or sets errno and returns NULL.
static wchar_t *utf8_to_wide(const char *text) {
    int count = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, NULL, 0);
    if (count <= 0) {
        errno = EILSEQ;
        return NULL;
    }
    wchar_t *result = (wchar_t *)malloc((size_t)count * sizeof(wchar_t));
    if (!result) {
        errno = ENOMEM;
        return NULL;
    }
    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, -1, result, count)) {
        free(result);
        errno = EILSEQ;
        return NULL;
    }
    return result;
}

// Returns an absolute path that starts with `\\?\` and that the caller frees, or sets errno and
// returns NULL. Windows limits other paths to 260 characters with the final null, unless the
// program opts in to long paths ("Maximum Path Length Limitation" in its documentation).
static wchar_t *extended_length_path(const char *text) {
    wchar_t *input = utf8_to_wide(text);
    if (!input)
        return NULL;
    // The caller already gave an extended-length or device path.
    if (wcsncmp(input, L"\\\\?\\", 4) == 0 || wcsncmp(input, L"\\\\.\\", 4) == 0)
        return input;
    DWORD count = GetFullPathNameW(input, 0, NULL, NULL);
    if (!count) {
        free(input);
        errno = EINVAL;
        return NULL;
    }
    wchar_t *absolute = (wchar_t *)malloc((size_t)count * sizeof(wchar_t));
    if (!absolute) {
        free(input);
        errno = ENOMEM;
        return NULL;
    }
    DWORD used = GetFullPathNameW(input, count, absolute, NULL);
    free(input);
    if (!used || used >= count) {
        free(absolute);
        errno = EINVAL;
        return NULL;
    }
    int unc = absolute[0] == L'\\' && absolute[1] == L'\\';
    const wchar_t *prefix = unc ? L"\\\\?\\UNC\\" : L"\\\\?\\";
    size_t prefix_length = wcslen(prefix);
    const wchar_t *tail = absolute + (unc ? 2 : 0);
    size_t tail_length = wcslen(tail);
    wchar_t *result = (wchar_t *)malloc((prefix_length + tail_length + 1) * sizeof(wchar_t));
    if (!result) {
        free(absolute);
        errno = ENOMEM;
        return NULL;
    }
    memcpy(result, prefix, prefix_length * sizeof(wchar_t));
    memcpy(result + prefix_length, tail, (tail_length + 1) * sizeof(wchar_t));
    free(absolute);
    return result;
}
#endif
#ifdef _MSC_VER
__declspec(thread) static int last_write_error = 0;
#else
static _Thread_local int last_write_error = 0;
#endif

void neuroimg_reset_write_status(void) { last_write_error = 0; }
int neuroimg_last_write_error(void) { return last_write_error; }
void neuroimg_record_write_error(void) { last_write_error = EIO; }
int neuroimg_checked_fclose(FILE *stream) {
    // fclose reports only its own errors, so check for an earlier failed write first.
    int failed = ferror(stream);
    int result = fclose(stream);
    if (failed || result != 0)
        last_write_error = errno ? errno : EIO;
    return result != 0 ? result : (failed ? EOF : 0);
}

int neuroimg_utf8_open(const char *filename, int flags, int permissions) {
#ifdef _WIN32
    wchar_t *name = extended_length_path(filename);
    if (!name)
        return -1;
    int descriptor = _wopen(name, flags, permissions);
    int error = errno;
    free(name);
    errno = error;
    return descriptor;
#else
    return open(filename, flags, permissions);
#endif
}
FILE *neuroimg_utf8_fopen(const char *filename, const char *mode) {
    if (mode[0] == 'w') {
        // O_EXCL makes the open fail for a file that exists.
        int flags = (strchr(mode, '+') ? O_RDWR : O_WRONLY) | O_CREAT | O_EXCL;
#ifdef _WIN32
        // Text mode writes a carriage return before each line feed, so a stored `\r\n` would become
        // `\r\r\n`.
        flags |= _O_NOINHERIT | _O_BINARY;
        int descriptor = neuroimg_utf8_open(filename, flags, _S_IREAD | _S_IWRITE);
#else
        flags |= O_CLOEXEC;
        int descriptor = neuroimg_utf8_open(filename, flags, 0666);
#endif
        if (descriptor < 0) {
            last_write_error = errno;
            return NULL;
        }
#ifdef _WIN32
        FILE *stream = _fdopen(descriptor, strchr(mode, '+') ? "w+b" : "wb");
        if (!stream)
            _close(descriptor);
#else
        FILE *stream = fdopen(descriptor, mode);
        if (!stream)
            close(descriptor);
#endif
        return stream;
    }
#ifdef _WIN32
    wchar_t *name = extended_length_path(filename);
    if (!name)
        return NULL;
    wchar_t *modes = utf8_to_wide(mode);
    if (!modes) {
        free(name);
        return NULL;
    }
    FILE *stream = _wfopen(name, modes);
    free(name);
    free(modes);
    return stream;
#else
    return fopen(filename, mode);
#endif
}
gzFile neuroimg_utf8_gzopen(const char *filename, const char *mode) {
    // Only the readers use this adapter. Compressed output goes through BinaryFile.
    if (mode[0] != 'r') {
        errno = EINVAL;
        return NULL;
    }
#ifdef _WIN32
    int descriptor = neuroimg_utf8_open(filename, _O_BINARY | _O_NOINHERIT | _O_RDONLY, 0);
    if (descriptor < 0)
        return NULL;
    gzFile stream = gzdopen(descriptor, mode);
    if (!stream)
        _close(descriptor);
    return stream;
#else
    return gzopen(filename, mode);
#endif
}
