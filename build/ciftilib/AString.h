// SPDX-FileCopyrightText: 2014 Washington University School of Medicine
// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

// Replaces CiftiLib's Common/AString.h, which needs Qt or glibmm. A string is UTF-8 text in a
// std::string. The names match the upstream API.

#pragma once
#include <array>
#include <charconv>
#include <cstdint>
#include <iomanip>
#include <limits>
#include <locale>
#include <sstream>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <vector>
namespace cifti {
using AString = std::string;
#define ASTRING_TO_CSTR(value) ((value).c_str())
#define ASTRING_UTF8_RAW(value) ((value).c_str())
inline std::string AString_to_std_string(const AString &text) { return text; }
inline AString AString_substr(const AString &text, size_t start, size_t count = std::string::npos) {
    return text.substr(start, count);
}
inline bool AString_endsWith(const AString &text, const AString &suffix) {
    return text.size() >= suffix.size() &&
           text.compare(text.size() - suffix.size(), suffix.size(), suffix) == 0;
}
inline AString AString_from_latin1(const char *text, const int &size) {
    AString result;
    for (int i = 0; i < size; ++i) {
        unsigned char c = text[i];
        if (c < 128)
            result += c;
        else {
            result += char(0xc0 | (c >> 6));
            result += char(0x80 | (c & 63));
        }
    }
    return result;
}
template <class T> AString AString_number(const T &value) {
    if constexpr (std::is_integral_v<T> && !std::is_same_v<T, bool> && !std::is_same_v<T, char> &&
                  !std::is_same_v<T, signed char> && !std::is_same_v<T, unsigned char>) {
        std::array<char, std::numeric_limits<T>::digits10 + 3> buffer;
        auto converted = std::to_chars(buffer.data(), buffer.data() + buffer.size(), value);
        if (converted.ec != std::errc{})
            throw std::runtime_error("Integer formatting failed");
        return AString(buffer.data(), converted.ptr);
    }
    std::ostringstream stream;
    stream.imbue(std::locale::classic());
    stream << std::setprecision(std::numeric_limits<T>::max_digits10) << value;
    return stream.str();
}
template <class T> AString AString_number_fixed(const T &value, const int &decimals) {
    std::ostringstream stream;
    stream.imbue(std::locale::classic());
    stream << std::fixed << std::setprecision(decimals) << value;
    return stream.str();
}
std::vector<AString> AString_split(const AString &, const char &);
std::vector<AString> AString_split_whitespace(const AString &);
int64_t AString_toInt(const AString &, bool &);
// Reads an integer like AString_toInt, and throws if it is below -limit or above limit.
int64_t AString_toIntWithin(const AString &, bool &, int64_t limit);
float AString_toFloat(const AString &, bool &);
double AString_toDouble(const AString &, bool &);
} // namespace cifti
