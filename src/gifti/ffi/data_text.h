// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

// Collects the text of one data or matrix element, checks it and decodes it at once. The reader of
// gifti_clib loses characters between two pieces of text and accepts damaged text. Only gifti_xml.c
// includes this file. src/gifti/ffi/bridge.cxx locks each read, so static state is safe.
#pragma once
#include <ctype.h>
#include <errno.h>
#include <limits.h>
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static char *neuroimg_text;
static size_t neuroimg_text_length;
static size_t neuroimg_text_capacity;
static int neuroimg_text_failed;
// Compressed bytes of the latest array. gifti_clib counts them in `xd->dind`, which a later
// transform overwrites.
static long long neuroimg_zlib_bytes;
// Length of a short text at the end of its latest character data (CDATA) section, or -1 without a
// section. A short text is a metadata name or value, a label, or the name of a coordinate space.
// gifti_clib collects it through `xd->cdata`.
static long long neuroimg_section_end = -1;
// Open elements below the depth that gifti_clib can store.
static int neuroimg_excess_depth;
// Data elements of the latest array.
static int neuroimg_data_elements;

// Reads the next part of a file that can be gzip-compressed. Returns -1 for a damaged file.
static int neuroimg_read_part(gzFile stream, char *buffer, int size) {
    int received = gzread(stream, buffer, (unsigned int)size);
    int error = Z_OK;
    gzerror(stream, &error);
    return error == Z_OK || error == Z_STREAM_END ? received : -1;
}

static void neuroimg_text_start(void) {
    free(neuroimg_text);
    neuroimg_text = NULL;
    neuroimg_text_length = 0;
    neuroimg_text_capacity = 0;
    neuroimg_text_failed = 0;
}

static void neuroimg_text_add(const char *text, int length) {
    if (neuroimg_text_failed || length <= 0)
        return;
    size_t needed = neuroimg_text_length + (size_t)length;
    if (needed >= neuroimg_text_capacity) {
        char *grown = (char *)realloc(neuroimg_text, needed * 2);
        if (!grown) {
            neuroimg_text_failed = 1;
            return;
        }
        neuroimg_text = grown;
        neuroimg_text_capacity = needed * 2;
    }
    memcpy(neuroimg_text + neuroimg_text_length, text, (size_t)length);
    neuroimg_text_length = needed;
    neuroimg_text[needed] = '\0';
}

// Returns 1 if the text has `expected` words and no hexadecimal number, which strtod would accept.
static int neuroimg_text_has_words(long long expected) {
    long long words = 0;
    int in_word = 0;
    for (size_t i = 0; i < neuroimg_text_length; ++i) {
        unsigned char character = (unsigned char)neuroimg_text[i];
        if (character > 127 || character == 'x' || character == 'X')
            return 0;
        words += !isspace(character) && !in_word;
        in_word = !isspace(character);
    }
    return !neuroimg_text_failed && words == expected;
}

// Whether each integer of the text fits in 32 bits. gifti_clib drops the higher bits.
static int neuroimg_text_fits_int32(void) {
    char *text = neuroimg_text;
    for (;;) {
        char *end;
        errno = 0;
        long long value = strtoll(text, &end, 10);
        if (errno == ERANGE || value < INT32_MIN || value > INT32_MAX)
            return 0;
        if (end == text)
            return 1;
        text = end;
    }
}

// Removes white space from Base64 text and returns the number of bytes that the text encodes.
// Returns -1 for text that is not padded Base64.
static long long neuroimg_text_compact_base64(void) {
    size_t length = 0;
    for (size_t i = 0; i < neuroimg_text_length; ++i)
        if (!isspace((unsigned char)neuroimg_text[i]))
            neuroimg_text[length++] = neuroimg_text[i];
    neuroimg_text_length = length;
    if (neuroimg_text_failed || length == 0 || length % 4 != 0 || length > INT_MAX - 2)
        return -1;
    int padding = neuroimg_text[length - 1] != '=' ? 0 : neuroimg_text[length - 2] != '=' ? 1 : 2;
    if (memchr(neuroimg_text, '=', length - (size_t)padding) ||
        count_bad_b64_chars(neuroimg_text, (int)length) > 0)
        return -1;
    return (long long)length / 4 * 3 - padding;
}

// Starts a CDATA section. White space before the first section of a short text is layout.
static void neuroimg_text_section_start(gxml_data *xd) {
    char *text = xd->cdata && !xd->skip ? *xd->cdata : NULL;
    if (text && neuroimg_section_end < 0 && text[strspn(text, " \t\r\n")] == '\0') {
        free(text);
        *xd->cdata = NULL;
    }
}

// Ends an element. Returns whether that ends a name, a value or another short text too.
//
// Text continues after a CDATA section and after a skipped element. White space between the last
// section and the end of the text is layout.
static int neuroimg_text_element_end(gxml_data *xd, int etype) {
    if (xd->skip)
        return 0;
    char *text = xd->cdata ? *xd->cdata : NULL;
    size_t length = text ? strlen(text) : 0;
    if (etype == GXML_ETYPE_CDATA) {
        if (xd->cdata)
            neuroimg_section_end = (long long)length;
        return 0;
    }
    // A failed allocation starts the text again, so the section can end past it.
    if (text && neuroimg_section_end >= 0 && neuroimg_section_end <= (long long)length) {
        char *rest = text + neuroimg_section_end;
        if (rest[strspn(rest, " \t\r\n")] == '\0')
            *rest = '\0';
    }
    neuroimg_section_end = -1;
    xd->cdata = NULL;
    return 1;
}

// Decodes the collected text into the array. Returns 0 if the text is damaged or of another size.
static int neuroimg_decode_data(gxml_data *xd, giiDataArray *da) {
    if (da->encoding == GIFTI_ENCODING_ASCII) {
        if (!neuroimg_text_has_words(da->nvals) ||
            (da->datatype == NIFTI_TYPE_INT32 && !neuroimg_text_fits_int32()))
            return 0;
    } else {
        long long bytes = neuroimg_text_compact_base64();
        if (bytes < 0 || (da->encoding == GIFTI_ENCODING_B64BIN && bytes != da->nvals * da->nbyper))
            return 0;
        if (da->encoding == GIFTI_ENCODING_B64GZ && bytes > xd->zlen &&
            update_partial_buffer(&xd->zdata, &xd->zlen, bytes, 1))
            return 0;
        // The buffer is null after an earlier allocation failed.
        if (da->encoding == GIFTI_ENCODING_B64GZ && !xd->zdata)
            return 0;
        neuroimg_zlib_bytes = bytes;
    }
    // With a buffer longer than the text, the decoder of gifti_clib decodes the text in one piece.
    if (neuroimg_text_length > INT_MAX - 2 ||
        update_partial_buffer(&xd->ddata, &xd->dlen, (long long)neuroimg_text_length + 2, 1) ||
        append_to_data(xd, neuroimg_text, (int)neuroimg_text_length))
        return 0;
    if (da->encoding == GIFTI_ENCODING_ASCII)
        return xd->dind == da->nvals;
    // pop_darray decompresses the bytes and checks their number.
    return da->encoding == GIFTI_ENCODING_B64GZ || xd->dind == da->nvals * da->nbyper;
}

// Decodes the collected text into the 16 numbers of the latest transform.
static int neuroimg_decode_transform(gxml_data *xd) {
    return neuroimg_text_has_words(16) && neuroimg_text_length <= INT_MAX - 2 &&
           !update_partial_buffer(&xd->xdata, &xd->xlen, (long long)neuroimg_text_length + 2, 1) &&
           !append_to_xform(xd, neuroimg_text, (int)neuroimg_text_length) && xd->dind == 16;
}
