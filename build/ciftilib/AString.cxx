// SPDX-FileCopyrightText: 2014 Washington University School of Medicine
// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

// Replaces CiftiLib's Common/AString.cxx. Number parsing ignores the system locale.

#include "AString.h"
#include "CiftiException.h"
namespace cifti {
std::vector<AString> AString_split(const AString &text, const char &delimiter) {
    std::vector<AString> result;
    size_t start = 0, end;
    while ((end = text.find(delimiter, start)) != std::string::npos) {
        result.push_back(text.substr(start, end - start));
        start = end + 1;
    }
    result.push_back(text.substr(start));
    return result;
}
std::vector<AString> AString_split_whitespace(const AString &text) {
    std::istringstream stream(text);
    stream.imbue(std::locale::classic());
    std::vector<AString> result;
    AString word;
    while (stream >> word)
        result.push_back(word);
    return result;
}
template <class T> T parse(const AString &text, bool &ok) {
    std::istringstream stream(text);
    stream.imbue(std::locale::classic());
    T value{};
    stream >> value;
    ok = !stream.fail() && stream.peek() == std::char_traits<char>::eof();
    return ok ? value : T{};
}
int64_t AString_toInt(const AString &text, bool &ok) {
    size_t offset = text.find_first_not_of(" \t\r\n\f\v");
    if (offset == std::string::npos) {
        ok = false;
        return 0;
    }
    if (text[offset] == '+') {
        ++offset;
        if (offset == text.size() || text[offset] == '-' || text[offset] == '+') {
            ok = false;
            return 0;
        }
    }
    int64_t value = 0;
    auto converted = std::from_chars(text.data() + offset, text.data() + text.size(), value);
    ok = converted.ec == std::errc{} && converted.ptr == text.data() + text.size();
    return ok ? value : 0;
}
int64_t AString_toIntWithin(const AString &text, bool &ok, int64_t limit) {
    const int64_t value = AString_toInt(text, ok);
    if (value < -limit || value > limit)
        throw CiftiException("The number " + text + " is out of range");
    return value;
}
float AString_toFloat(const AString &text, bool &ok) { return parse<float>(text, ok); }
double AString_toDouble(const AString &text, bool &ok) { return parse<double>(text, ok); }
} // namespace cifti
