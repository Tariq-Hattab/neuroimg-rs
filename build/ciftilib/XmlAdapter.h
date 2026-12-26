// SPDX-FileCopyrightText: 2014 Washington University School of Medicine
// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

// Replaces CiftiLib's Common/XmlAdapter.h, which needs Qt or libxml++. This version uses pugixml.
// The names match the upstream API.

#pragma once
#include "AString.h"
#include "CiftiException.h"
#include "pugixml.hpp"
#include <map>
#include <vector>
namespace cifti {
class XmlReader {
  public:
    enum NodeType { None = 0, Element = 1, Text = 3, CDATA = 4, EndElement = 15 };

  private:
    struct Event {
        pugi::xml_node node;
        NodeType type;
    };
    pugi::xml_document document;
    std::vector<Event> events;
    size_t current = 0;
    const Event *event() const { return current < events.size() ? &events[current] : nullptr; }

  public:
    XmlReader(const unsigned char *bytes, size_t count) {
        auto parsed = document.load_buffer(
            bytes, count, pugi::parse_default | pugi::parse_ws_pcdata, pugi::encoding_utf8);
        if (!parsed)
            throw CiftiException(AString("XML: ") + parsed.description());
        std::vector<std::pair<pugi::xml_node, bool>> pending;
        for (auto node = document.last_child(); node; node = node.previous_sibling())
            pending.emplace_back(node, false);
        while (!pending.empty()) {
            auto item = pending.back();
            pending.pop_back();
            auto node = item.first;
            if (item.second) {
                events.push_back({node, EndElement});
                continue;
            }
            switch (node.type()) {
            case pugi::node_element:
                events.push_back({node, Element});
                if (node.first_child()) {
                    pending.emplace_back(node, true);
                    for (auto child = node.last_child(); child; child = child.previous_sibling())
                        pending.emplace_back(child, false);
                }
                break;
            case pugi::node_pcdata:
                events.push_back({node, Text});
                break;
            case pugi::node_cdata:
                events.push_back({node, CDATA});
                break;
            default:
                break;
            }
        }
    }
    bool next() {
        if (!event())
            return false;
        auto node = event()->node;
        if (event()->type == Element && !is_empty_element()) {
            while (current < events.size() &&
                   !(events[current].node == node && events[current].type == EndElement))
                ++current;
        }
        return read();
    }
    bool read() {
        if (current < events.size())
            ++current;
        return current < events.size();
    }
    NodeType get_node_type() const { return event() ? event()->type : None; }
    bool is_empty_element() const {
        return event() && event()->type == Element && !event()->node.first_child();
    }
    AString get_local_name() const {
        if (!event())
            return "";
        AString value = event()->node.name();
        auto colon = value.find(':');
        return colon == AString::npos ? value : value.substr(colon + 1);
    }
    AString get_value() const { return event() ? event()->node.value() : ""; }
    AString get_attribute(const AString &name) const {
        return event() ? event()->node.attribute(name.c_str()).value() : "";
    }
};
class XmlWriter {
    pugi::xml_document document;
    std::vector<pugi::xml_node> stack;

  public:
    void writeStartDocument() {
        auto declaration = document.append_child(pugi::node_declaration);
        declaration.append_attribute("version") = "1.0";
        declaration.append_attribute("encoding") = "UTF-8";
    }
    void writeEndDocument() {
        if (!stack.empty())
            throw CiftiException("XML elements remain open");
    }
    void writeStartElement(const AString &name) {
        stack.push_back((stack.empty() ? document : stack.back()).append_child(name.c_str()));
    }
    void writeEndElement() {
        if (stack.empty())
            throw CiftiException("XML element stack is empty");
        stack.pop_back();
    }
    void writeCharacters(const AString &text) {
        if (stack.empty())
            throw CiftiException("XML text has no element");
        stack.back().append_child(pugi::node_pcdata).set_value(text.c_str());
    }
    void writeTextElement(const AString &name, const AString &text) {
        writeStartElement(name);
        writeCharacters(text);
        writeEndElement();
    }
    void writeAttribute(const AString &name, const AString &text) {
        if (stack.empty())
            throw CiftiException("XML attribute has no element");
        stack.back().append_attribute(name.c_str()).set_value(text.c_str());
    }
    std::vector<char> getXmlData() const {
        struct Writer : pugi::xml_writer {
            std::vector<char> bytes;
            void write(const void *data, size_t size) override {
                const char *first = static_cast<const char *>(data);
                bytes.insert(bytes.end(), first, first + size);
            }
        } writer;
        document.save(writer, "    ", pugi::format_default, pugi::encoding_utf8);
        writer.bytes.push_back('\0');
        return writer.bytes;
    }
};
struct XmlAttributesResult {
    struct OptionalStatus {
        bool present = false;
        AString value;
    };
    std::vector<AString> mandatoryVals;
    std::vector<OptionalStatus> optionalVals;
};
AString XmlReader_readElementText(XmlReader &);
bool XmlReader_readNextStartElement(XmlReader &);
AString XmlReader_elementName(XmlReader &);
XmlAttributesResult
XmlReader_parseAttributes(XmlReader &, const std::vector<AString> &,
                          const std::vector<AString> &optional = std::vector<AString>());
bool XmlReader_checkEndElement(XmlReader &, const AString &);
} // namespace cifti
