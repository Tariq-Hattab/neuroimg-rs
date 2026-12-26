// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

#pragma once
#include <exception>

void neuroimg_record_error(const char *message);

// Exceptions must stop at the C++ boundary. Rust reads the message on the calling thread.
template <class F> int catch_exceptions(F function) {
    try {
        function();
        return 0;
    } catch (const std::exception &e) {
        neuroimg_record_error(e.what());
        return -1;
    } catch (...) {
        neuroimg_record_error("Unknown native image error");
        return -1;
    }
}
