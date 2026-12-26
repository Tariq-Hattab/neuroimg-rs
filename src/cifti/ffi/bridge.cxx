// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

#include "bridge_error.h"
#include "Cifti/Label.h"
#include "CiftiFile.h"
#include <algorithm>
#include <limits>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string>
#include <vector>
using namespace cifti;
namespace {
thread_local std::string result_text;
// The values match the MAP_KIND_ constants in bindings.rs.
enum MapKind { MAP_KIND_SERIES = 1, MAP_KIND_SCALARS = 2, MAP_KIND_LABELS = 3 };
// An opened file uses only `file`. A builder collects the other members until neuroimg_cifti_write.
struct Cifti {
    CiftiFile file;
    CiftiBrainModelsMap brain;
    CiftiScalarsMap scalars;
    CiftiLabelsMap labels;
    std::vector<LabelTable> label_tables;
    CiftiSeriesMap series;
    int map_kind = 0;
};
Cifti &cifti_handle(void *file) {
    if (!file)
        throw std::runtime_error("Missing CIFTI handle");
    return *static_cast<Cifti *>(file);
}
// CiftiLib's StructureEnum sets its initialized flag before it fills its table. Another thread
// that sees the flag can then read an unfinished table. This call fills it once, under a lock.
void initialize_structure_names() {
    static std::once_flag initialized;
    std::call_once(initialized,
                   [] { (void)StructureEnum::toCiftiName(StructureEnum::CORTEX_LEFT); });
}
StructureEnum::Enum parse_structure(const char *text) {
    std::string name(text);
    if (name.compare(0, 16, "CIFTI_STRUCTURE_") != 0)
        name = "CIFTI_STRUCTURE_" + name;
    bool valid = false;
    auto result = StructureEnum::fromCiftiName(name, &valid);
    if (!valid)
        throw std::runtime_error("Invalid CIFTI structure: " + name);
    return result;
}
// Dimension 0 is the map axis. Dimension 1 is the brain-model axis.
const CiftiXML &xml(void *file) { return cifti_handle(file).file.getCiftiXML(); }
const CiftiBrainModelsMap &brain(void *file) { return xml(file).getBrainModelsMap(1); }

} // namespace
extern "C" {
void *neuroimg_cifti_open(const char *path) {
    std::unique_ptr<Cifti> result;
    if (catch_exceptions([&] {
            initialize_structure_names();
            result.reset(new Cifti);
            result->file.openFile(path);
            const auto &dims = result->file.getDimensions();
            if (dims.size() != 2 || dims[0] <= 0 || dims[1] <= 0 ||
                result->file.getCiftiXML().getMappingType(1) != CiftiMappingType::BRAIN_MODELS)
                throw std::runtime_error("Expected a dense two-dimensional CIFTI matrix");
        }) != 0)
        return nullptr;
    return result.release();
}
void neuroimg_cifti_close(void *file) { delete static_cast<Cifti *>(file); }
int64_t neuroimg_cifti_dimension(void *file, int dimension) {
    int64_t result = -1;
    if (catch_exceptions([&] { result = cifti_handle(file).file.getDimensions().at(dimension); }) !=
        0)
        return -1;
    return result;
}
int neuroimg_cifti_read_rows(void *file, int64_t start, int64_t count, float *output) {
    return catch_exceptions([&] { cifti_handle(file).file.getRows(output, start, count); });
}
int neuroimg_cifti_read_column(void *file, int64_t column, float *output) {
    return catch_exceptions([&] {
        auto &cifti = cifti_handle(file).file;
        if (column < 0 || column >= cifti.getDimensions()[0])
            throw std::runtime_error("CIFTI column is out of range");
        cifti.getColumn(output, column);
    });
}
int64_t neuroimg_cifti_model_count(void *file) {
    int64_t result = -1;
    if (catch_exceptions([&] { result = brain(file).getModelInfo().size(); }) != 0)
        return -1;
    return result;
}
const char *neuroimg_cifti_model_info(void *file, int64_t index, int64_t *offset, int64_t *count,
                                      int64_t *surface_vertex_count) {
    if (catch_exceptions([&] {
            const auto &b = brain(file);
            auto info = b.getModelInfo().at(static_cast<size_t>(index));
            *offset = info.m_indexStart;
            *count = info.m_indexCount;
            *surface_vertex_count = info.m_type == CiftiBrainModelsMap::SURFACE
                                        ? b.getSurfaceNumberOfNodes(info.m_structure)
                                        : 0;
            result_text = StructureEnum::toCiftiName(info.m_structure);
        }) != 0)
        return nullptr;
    return result_text.c_str();
}
int neuroimg_cifti_model_locations(void *file, int64_t index, int64_t *coordinates) {
    return catch_exceptions([&] {
        const auto &b = brain(file);
        auto info = b.getModelInfo().at(static_cast<size_t>(index));
        const auto &values = info.m_type == CiftiBrainModelsMap::SURFACE
                                 ? b.getNodeList(info.m_structure)
                                 : b.getVoxelList(info.m_structure);
        std::copy(values.begin(), values.end(), coordinates);
    });
}
int neuroimg_cifti_volume_space(void *file, double *affine, int64_t *dimensions) {
    int present = 0;
    if (catch_exceptions([&] {
            const auto &b = brain(file);
            if (b.hasVolumeData()) {
                present = 1;
                const auto &space = b.getVolumeSpace();
                for (int i = 0; i < 3; ++i)
                    dimensions[i] = space.getDims()[i];
                const auto &sform = space.getSform();
                for (int r = 0; r < 4; ++r)
                    for (int c = 0; c < 4; ++c)
                        affine[r * 4 + c] = sform[r][c];
            }
        }) != 0)
        return -1;
    return present;
}
int neuroimg_cifti_map_kind(void *file) {
    int result = -1;
    if (catch_exceptions([&] {
            switch (xml(file).getMappingType(0)) {
            case CiftiMappingType::SERIES:
                result = MAP_KIND_SERIES;
                break;
            case CiftiMappingType::SCALARS:
                result = MAP_KIND_SCALARS;
                break;
            case CiftiMappingType::LABELS:
                result = MAP_KIND_LABELS;
                break;
            default:
                throw std::runtime_error("Expected dense series, scalar or label maps");
            }
        }) != 0)
        return -1;
    return result;
}
int neuroimg_cifti_series(void *file, double *start, double *step) {
    return catch_exceptions([&] {
        const auto &s = xml(file).getSeriesMap(0);
        if (s.getUnit() != CiftiSeriesMap::SECOND)
            throw std::runtime_error("Expected a series measured in seconds");
        *start = s.getStart();
        *step = s.getStep();
    });
}
const char *neuroimg_cifti_map_name(void *file, int64_t index) {
    if (catch_exceptions([&] {
            const auto &source = xml(file);
            if (source.getMappingType(0) == CiftiMappingType::SCALARS)
                result_text = source.getScalarsMap(0).getMapName(index);
            else if (source.getMappingType(0) == CiftiMappingType::LABELS)
                result_text = source.getLabelsMap(0).getMapName(index);
            else
                result_text = "map";
        }) != 0)
        return nullptr;
    return result_text.c_str();
}
int64_t neuroimg_cifti_label_keys(void *file, int64_t map, int32_t *keys, int64_t capacity) {
    int64_t count = -1;
    if (catch_exceptions([&] {
            auto all = xml(file).getLabelsMap(0).getMapLabelTable(map).getKeys();
            count = all.size();
            if (keys) {
                if (capacity < count)
                    throw std::runtime_error("Label-key buffer is too short");
                std::copy(all.begin(), all.end(), keys);
            }
        }) != 0)
        return -1;
    return count;
}
const char *neuroimg_cifti_label(void *file, int64_t map, int32_t key, float *rgba) {
    if (catch_exceptions([&] {
            const auto &table = xml(file).getLabelsMap(0).getMapLabelTable(map);
            auto label = table.getLabel(key);
            if (!label)
                throw std::runtime_error("Unknown label key");
            result_text = table.getLabelName(key);
            label->getColor(rgba);
        }) != 0)
        return nullptr;
    return result_text.c_str();
}
void *neuroimg_cifti_builder() {
    std::unique_ptr<Cifti> result;
    if (catch_exceptions([&] {
            initialize_structure_names();
            result.reset(new Cifti);
        }) != 0)
        return nullptr;
    return result.release();
}

int neuroimg_cifti_add_surface(void *file, const char *name, int64_t surface_vertex_count,
                               const int64_t *vertices, int64_t count) {
    return catch_exceptions([&] {
        cifti_handle(file).brain.addSurfaceModel(surface_vertex_count, parse_structure(name),
                                                 std::vector<int64_t>(vertices, vertices + count));
    });
}
int neuroimg_cifti_set_volume_space(void *file, const double *affine, const int64_t *dimensions) {
    return catch_exceptions([&] {
        // VolumeSpace accepts only a float matrix, so each value is rounded to 32 bits.
        std::vector<std::vector<float>> matrix(4, std::vector<float>(4));
        for (int r = 0; r < 4; ++r)
            for (int c = 0; c < 4; ++c)
                matrix[r][c] = static_cast<float>(affine[r * 4 + c]);
        cifti_handle(file).brain.setVolumeSpace(VolumeSpace(dimensions, matrix));
    });
}
int neuroimg_cifti_add_voxels(void *file, const char *name, const int64_t *voxels, int64_t count) {
    return catch_exceptions([&] {
        cifti_handle(file).brain.addVolumeModel(parse_structure(name),
                                                std::vector<int64_t>(voxels, voxels + count * 3));
    });
}
int neuroimg_cifti_set_maps(void *file, int kind, int64_t count, double start, double step) {
    return catch_exceptions([&] {
        auto &builder = cifti_handle(file);
        builder.map_kind = kind;
        if (kind == MAP_KIND_SERIES)
            builder.series = CiftiSeriesMap(count, start, step);
        else if (kind == MAP_KIND_SCALARS)
            builder.scalars.setLength(count);
        else if (kind == MAP_KIND_LABELS) {
            builder.labels.setLength(count);
            LabelTable empty;
            empty.clear();
            builder.label_tables.assign(count, empty);
        } else
            throw std::runtime_error("Invalid CIFTI map type");
    });
}
int neuroimg_cifti_set_map_name(void *file, int64_t index, const char *name) {
    return catch_exceptions([&] {
        auto &builder = cifti_handle(file);
        if (builder.map_kind == MAP_KIND_SCALARS)
            builder.scalars.setMapName(index, name);
        else if (builder.map_kind == MAP_KIND_LABELS)
            builder.labels.setMapName(index, name);
        else
            throw std::runtime_error("Series maps do not have names");
    });
}
int neuroimg_cifti_add_label(void *file, int64_t map, int32_t key, const char *name,
                             const float *rgba) {
    return catch_exceptions([&] {
        LabelTable &table = cifti_handle(file).label_tables.at(map);
        table.setLabel(key, name, rgba[0], rgba[1], rgba[2], rgba[3]);
    });
}
int neuroimg_cifti_write(void *file, const char *path, const float *values) {
    return catch_exceptions([&] {
        auto &builder = cifti_handle(file);
        CiftiXML header;
        header.setNumberOfDimensions(2);
        header.setMap(1, builder.brain);
        if (builder.map_kind == MAP_KIND_SERIES)
            header.setMap(0, builder.series);
        else if (builder.map_kind == MAP_KIND_SCALARS)
            header.setMap(0, builder.scalars);
        else if (builder.map_kind == MAP_KIND_LABELS) {
            for (size_t i = 0; i < builder.label_tables.size(); ++i)
                builder.labels.setMapLabelTable(i, builder.label_tables[i]);
            header.setMap(0, builder.labels);
        } else
            throw std::runtime_error("CIFTI maps have not been configured");
        builder.file.setCiftiXML(header, false);
        builder.file.setWritingFile(path, CiftiVersion(2, 0), CiftiFile::LITTLE);
        const auto &dims = builder.file.getDimensions();
        // A one-map matrix is one contiguous column. build/ciftilib/patch.rs makes setColumn write
        // such a column in one call.
        if (dims[0] == 1)
            builder.file.setColumn(values, 0);
        else
            for (int64_t i = 0; i < dims[1]; ++i)
                builder.file.setRow(values + i * dims[0], i);
        builder.file.close();
    });
}
}
