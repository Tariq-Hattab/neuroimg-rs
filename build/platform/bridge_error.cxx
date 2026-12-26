// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

#include "bridge_error.h"
#include <string>

namespace {
thread_local std::string error_text;
}

extern "C" const char *neuroimg_error() { return error_text.c_str(); }
void neuroimg_record_error(const char *message) {
    try {
        error_text = message;
    } catch (...) {
        // This text fits inside the string object, so it needs no allocation.
        error_text = "Out of memory";
    }
}
