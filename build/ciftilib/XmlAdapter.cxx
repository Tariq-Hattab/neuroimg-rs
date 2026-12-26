// SPDX-FileCopyrightText: 2014 Washington University School of Medicine
// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

// Replaces CiftiLib's Common/XmlAdapter.cxx for the XmlReader in XmlAdapter.h.

#include "XmlAdapter.h"
namespace cifti {
XmlAttributesResult XmlReader_parseAttributes(XmlReader &xml, const std::vector<AString> &required,
                                              const std::vector<AString> &optional) {
    XmlAttributesResult result;
    for (const auto &name : required) {
        auto value = xml.get_attribute(name);
        if (value.empty())
            throw CiftiException(xml.get_local_name() + " element is missing " + name);
        result.mandatoryVals.push_back(value);
    }
    for (const auto &name : optional) {
        auto value = xml.get_attribute(name);
        result.optionalVals.push_back({!value.empty(), value});
    }
    return result;
}
bool XmlReader_checkEndElement(XmlReader &xml, const AString &name) {
    return (xml.get_node_type() == XmlReader::EndElement || xml.is_empty_element()) &&
           xml.get_local_name() == name;
}
AString XmlReader_readElementText(XmlReader &xml) {
    AString result;
    const AString name = xml.get_local_name();
    if (xml.is_empty_element())
        return result;
    while (xml.read()) {
        switch (xml.get_node_type()) {
        case XmlReader::Element:
            throw CiftiException("Unexpected element in " + name);
        case XmlReader::Text:
        case XmlReader::CDATA:
            result += xml.get_value();
            break;
        case XmlReader::EndElement:
            return result;
        default:
            break;
        }
    }
    throw CiftiException("Unclosed XML element " + name);
}
bool XmlReader_readNextStartElement(XmlReader &xml) {
    if (xml.is_empty_element())
        return false;
    while (xml.read()) {
        if (xml.get_node_type() == XmlReader::Element)
            return true;
        if (xml.get_node_type() == XmlReader::EndElement)
            return false;
    }
    return false;
}
AString XmlReader_elementName(XmlReader &xml) { return xml.get_local_name(); }
} // namespace cifti
