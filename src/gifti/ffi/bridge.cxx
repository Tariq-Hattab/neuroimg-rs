// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: MIT OR Apache-2.0

// The C functions that bindings.rs declares to read and write surfaces in the
// Geometry Format under the Neuroimaging Informatics Technology Initiative (GIFTI).

#include "gifti_io.h"
#include "platform_io.h"
#include <algorithm>
#include <cerrno>
#include <climits>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <locale.h>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string>
#ifdef __APPLE__
#include <xlocale.h>
#endif

#include "bridge_error.h"
namespace {
// The values match MetadataSection in bindings.rs.
enum MetadataSection { METADATA_FILE = 0, METADATA_POINTSET = 1, METADATA_TRIANGLES = 2 };
// `image` holds the arrays. `points` is the last pointset array, and `pointsets` counts them.
struct Gifti {
    gifti_image *image = nullptr;
    giiDataArray *triangles = nullptr;
    giiDataArray *points = nullptr;
    int pointsets = 0;
    ~Gifti() {
        if (image)
            gifti_free_image(image);
    }
};
// gifti_clib keeps its parser state and settings in global variables, so one thread at a
// time may create, read, write or free an image.
std::mutex gifti_mutex;
// Gives this thread the "C" locale until the end of a block. gifti_clib reads and writes numbers
// with the locale of the thread, which can have a comma before the decimals.
class ClassicLocale {
#ifdef _WIN32
    const int mode = _configthreadlocale(_ENABLE_PER_THREAD_LOCALE);
    const std::string previous = setlocale(LC_ALL, nullptr);

  public:
    ClassicLocale() { setlocale(LC_ALL, "C"); }
    ~ClassicLocale() {
        setlocale(LC_ALL, previous.c_str());
        _configthreadlocale(mode);
    }
#else
    const locale_t classic = newlocale(LC_ALL_MASK, "C", static_cast<locale_t>(0));
    const locale_t previous = uselocale(classic);

  public:
    ClassicLocale() {
        if (!classic)
            throw std::bad_alloc();
    }
    ~ClassicLocale() {
        uselocale(previous);
        freelocale(classic);
    }
#endif
    ClassicLocale(const ClassicLocale &) = delete;
    ClassicLocale &operator=(const ClassicLocale &) = delete;
};
Gifti &gifti_handle(void *file) {
    if (!file)
        throw std::runtime_error("Missing GIFTI handle");
    return *static_cast<Gifti *>(file);
}
// The patched gifti_xml.c sets `data` to null for an array that it cannot decode in full.
void require_data(const giiDataArray &array) {
    if (array.nvals > 0 && !array.data)
        throw std::runtime_error("GIFTI array data is missing, damaged or of another size");
}
giiDataArray &points(Gifti &file) {
    auto *array = file.points;
    if (file.pointsets != 1 || !array || array->num_dim != 2 || array->dims[1] != 3 ||
        array->dims[0] <= 0 || array->datatype != NIFTI_TYPE_FLOAT32 ||
        array->nvals != static_cast<int64_t>(array->dims[0]) * 3)
        throw std::runtime_error(
            "Expected one float32 GIFTI pointset with three coordinates per vertex");
    require_data(*array);
    return *array;
}
giiMetaData &metadata(Gifti &file, int section) {
    if (section == METADATA_FILE)
        return file.image->meta;
    if (section == METADATA_POINTSET)
        return points(file).meta;
    if (section == METADATA_TRIANGLES)
        return file.triangles->meta;
    throw std::runtime_error("Invalid GIFTI metadata selection");
}
void replace_string(char *&destination, const char *source) {
    char *copy = gifti_strdup(source);
    if (!copy)
        throw std::bad_alloc();
    free(destination);
    destination = copy;
}
void set_array_layout(giiDataArray &array, int rows, int intent, int datatype) {
    if (gifti_set_DA_defaults(&array))
        throw std::runtime_error("GIFTI array initialization failed");
    array.intent = intent;
    array.datatype = datatype;
    array.nbyper = 4;
    array.num_dim = 2;
    array.dims[0] = rows;
    array.dims[1] = 3;
    array.nvals = static_cast<int64_t>(rows) * 3;
    array.ind_ord = GIFTI_IND_ORD_ROW_MAJOR;
    array.encoding = GIFTI_ENCODING_B64GZ;
    array.endian = gifti_get_this_endian();
}
} // namespace

extern "C" {
void *neuroimg_gifti_open(const char *path) {
    std::lock_guard<std::mutex> lock(gifti_mutex);
    std::unique_ptr<Gifti> result;
    if (catch_exceptions([&] {
            result.reset(new Gifti);
            const ClassicLocale locale;
            // Read the file without its array data first. This function then rejects an external
            // array before gifti_clib reads any array data.
            result->image = gifti_read_image(path, 0);
            if (!result->image)
                throw std::runtime_error(std::string("The GIFTI file could not be read: ") + path);
            for (int i = 0; i < result->image->numDA; ++i) {
                const auto *array = result->image->darray[i];
                if (!array)
                    throw std::runtime_error("Missing GIFTI data array");
                // Inline arrays can retain a filename from an earlier export.
                if (array->encoding == GIFTI_ENCODING_EXTBIN)
                    throw std::runtime_error("External GIFTI binary arrays are unsupported");
                if (!gifti_valid_num_dim(array->num_dim, 0))
                    throw std::runtime_error("GIFTI array has an invalid Dimensionality");
                // gifti_clib allocates memory for the product of the axis lengths.
                int64_t values = 1;
                for (int axis = 0; axis < array->num_dim; ++axis) {
                    const int64_t length = array->dims[axis];
                    if (length < 0 || (length > 0 && values > INT64_MAX / length))
                        throw std::runtime_error("GIFTI array has an invalid size");
                    values *= length;
                }
                // gifti_clib leaves binary data of unknown byte order as it is.
                if ((array->intent == NIFTI_INTENT_TRIANGLE ||
                     array->intent == NIFTI_INTENT_POINTSET) &&
                    array->encoding != GIFTI_ENCODING_ASCII && array->endian != GIFTI_ENDIAN_BIG &&
                    array->endian != GIFTI_ENDIAN_LITTLE)
                    throw std::runtime_error("GIFTI array has no valid Endian");
                // gifti_clib reorders an array of unknown order as if it were column-major.
                if ((array->intent == NIFTI_INTENT_TRIANGLE ||
                     array->intent == NIFTI_INTENT_POINTSET) &&
                    array->ind_ord != GIFTI_IND_ORD_ROW_MAJOR &&
                    array->ind_ord != GIFTI_IND_ORD_COL_MAJOR)
                    throw std::runtime_error("GIFTI array has no valid ArrayIndexingOrder");
            }
            gifti_free_image(result->image);
            result->image = gifti_read_image(path, 1);
            if (!result->image)
                throw std::runtime_error(std::string("The GIFTI file could not be read: ") + path);
            for (int i = 0; i < result->image->numDA; ++i) {
                auto *array = result->image->darray[i];
                if (!array)
                    throw std::runtime_error("Missing GIFTI data array");
                if (array->intent == NIFTI_INTENT_TRIANGLE) {
                    if (result->triangles)
                        throw std::runtime_error("Expected one GIFTI triangle array");
                    result->triangles = array;
                } else if (array->intent == NIFTI_INTENT_POINTSET) {
                    result->points = array;
                    ++result->pointsets;
                }
            }
            const auto *array = result->triangles;
            if (!array || array->num_dim != 2 || array->dims[1] != 3 || array->dims[0] < 0 ||
                array->datatype != NIFTI_TYPE_INT32 ||
                array->nvals != static_cast<int64_t>(array->dims[0]) * 3)
                throw std::runtime_error("Expected an integer GIFTI triangle array "
                                         "with three indices per triangle");
            require_data(*array);
        }) != 0)
        return nullptr;
    return result.release();
}
int64_t neuroimg_gifti_triangle_count(void *file) { return gifti_handle(file).triangles->dims[0]; }
int neuroimg_gifti_triangles(void *file, int64_t *output) {
    return catch_exceptions([&] {
        const auto &gifti = gifti_handle(file);
        const auto *array = gifti.triangles;
        const auto *data = static_cast<const int32_t *>(array->data);
        // The indices have no vertex count to check against unless the file has one pointset.
        const bool bounded = gifti.pointsets == 1;
        for (int64_t row = 0; row < array->dims[0]; ++row)
            for (int64_t col = 0; col < 3; ++col) {
                int64_t index = array->ind_ord == GIFTI_IND_ORD_COL_MAJOR
                                    ? row + col * array->dims[0]
                                    : row * 3 + col;
                if (data[index] < 0)
                    throw std::runtime_error("Negative GIFTI vertex index");
                if (bounded && data[index] >= gifti.points->dims[0])
                    throw std::runtime_error("GIFTI vertex index exceeds the pointset");
                output[row * 3 + col] = data[index];
            }
    });
}
int64_t neuroimg_gifti_point_count(void *file) {
    int64_t count = -1;
    if (catch_exceptions([&] { count = points(gifti_handle(file)).dims[0]; }) != 0)
        return -1;
    return count;
}
int neuroimg_gifti_points(void *file, float *output) {
    return catch_exceptions([&] {
        const auto &array = points(gifti_handle(file));
        const auto *data = static_cast<const float *>(array.data);
        for (int64_t row = 0; row < array.dims[0]; ++row)
            for (int64_t col = 0; col < 3; ++col) {
                int64_t index = array.ind_ord == GIFTI_IND_ORD_COL_MAJOR ? row + col * array.dims[0]
                                                                         : row * 3 + col;
                output[row * 3 + col] = data[index];
            }
    });
}
int64_t neuroimg_gifti_metadata_count(void *file, int section) {
    int64_t count = -1;
    if (catch_exceptions([&] { count = metadata(gifti_handle(file), section).length; }) != 0)
        return -1;
    return count;
}
const char *neuroimg_gifti_metadata(void *file, int section, int64_t index, const char **key) {
    const char *result = nullptr;
    if (catch_exceptions([&] {
            const auto &meta = metadata(gifti_handle(file), section);
            if (index < 0 || index >= meta.length || !meta.name || !meta.value)
                throw std::runtime_error("Invalid GIFTI metadata entry");
            // gifti_clib stores a null pointer for an empty element.
            *key = meta.name[index] ? meta.name[index] : "";
            result = meta.value[index] ? meta.value[index] : "";
        }) != 0)
        return nullptr;
    return result;
}
int64_t neuroimg_gifti_coordinate_system_count(void *file) {
    int64_t count = -1;
    if (catch_exceptions([&] { count = points(gifti_handle(file)).numCS; }) != 0)
        return -1;
    return count;
}
int neuroimg_gifti_coordinate_system(void *file, int64_t index, const char **data_space,
                                     const char **transformed_space, double *transform) {
    return catch_exceptions([&] {
        const auto &array = points(gifti_handle(file));
        if (index < 0 || index >= array.numCS || !array.coordsys || !array.coordsys[index])
            throw std::runtime_error("Invalid GIFTI coordinate system");
        const auto &system = *array.coordsys[index];
        *data_space = system.dataspace ? system.dataspace : "";
        *transformed_space = system.xformspace ? system.xformspace : "";
        for (int r = 0; r < 4; ++r)
            for (int c = 0; c < 4; ++c)
                transform[r * 4 + c] = system.xform[r][c];
    });
}
void *neuroimg_gifti_builder(const float *vertices, int64_t vertex_count, const int32_t *triangles,
                             int64_t triangle_count) {
    std::lock_guard<std::mutex> lock(gifti_mutex);
    std::unique_ptr<Gifti> result;
    if (catch_exceptions([&] {
            if (vertex_count <= 0 || vertex_count > INT_MAX || triangle_count <= 0 ||
                triangle_count > INT_MAX)
                throw std::runtime_error("GIFTI geometry dimensions are out of range");
            // gifti_clib gives the compressed array a buffer of this size, which must fit in an
            // int.
            if (std::max(vertex_count, triangle_count) * 12 * 1.01 + 12 > INT_MAX)
                throw std::runtime_error("GIFTI geometry is too large to compress");
            result.reset(new Gifti);
            result->image = gifti_create_image(0, 0, 0, 0, nullptr, 0);
            if (!result->image || gifti_add_empty_darray(result->image, 2))
                throw std::runtime_error("GIFTI geometry allocation failed");
            result->points = result->image->darray[0];
            result->triangles = result->image->darray[1];
            result->pointsets = 1;
            set_array_layout(*result->points, static_cast<int>(vertex_count), NIFTI_INTENT_POINTSET,
                             NIFTI_TYPE_FLOAT32);
            set_array_layout(*result->triangles, static_cast<int>(triangle_count),
                             NIFTI_INTENT_TRIANGLE, NIFTI_TYPE_INT32);
            if (gifti_alloc_DA_data(result->image, nullptr, 0))
                throw std::runtime_error("GIFTI geometry data allocation failed");
            std::copy(vertices, vertices + vertex_count * 3,
                      static_cast<float *>(result->points->data));
            std::copy(triangles, triangles + triangle_count * 3,
                      static_cast<int32_t *>(result->triangles->data));
        }) != 0)
        return nullptr;
    return result.release();
}
int neuroimg_gifti_set_metadata(void *file, int section, const char *key, const char *text) {
    return catch_exceptions([&] {
        if (gifti_add_to_meta(&metadata(gifti_handle(file), section), key, text, 1))
            throw std::runtime_error("GIFTI metadata allocation failed");
    });
}
int neuroimg_gifti_add_coordinate_system(void *file, const char *data_space,
                                         const char *transformed_space, const double *transform) {
    return catch_exceptions([&] {
        auto &array = points(gifti_handle(file));
        if (gifti_add_empty_CS(&array))
            throw std::runtime_error("GIFTI coordinate-system allocation failed");
        auto &system = *array.coordsys[array.numCS - 1];
        replace_string(system.dataspace, data_space);
        replace_string(system.xformspace, transformed_space);
        for (int r = 0; r < 4; ++r)
            for (int c = 0; c < 4; ++c)
                system.xform[r][c] = transform[r * 4 + c];
    });
}
int neuroimg_gifti_write(void *file, const char *path) {
    std::lock_guard<std::mutex> lock(gifti_mutex);
    return catch_exceptions([&] {
        auto &gifti = gifti_handle(file);
        const ClassicLocale locale;
        if (!gifti_valid_gifti_image(gifti.image, 0))
            throw std::runtime_error("Invalid GIFTI surface geometry");
        // By default gifti_clib adds its version to the file metadata.
        const int previous = gifti_get_update_ok();
        gifti_set_update_ok(0);
        neuroimg_reset_write_status();
        // gifti_write_image ignores failed writes and closes, so platform_io.c records them.
        const int written = gifti_write_image(gifti.image, path, 1);
        gifti_set_update_ok(previous);
        const int error = neuroimg_last_write_error();
        if (written || error) {
            throw std::runtime_error(std::string("The GIFTI file could not be written: ") + path +
                                     ": " + std::strerror(error ? error : EIO));
        }
    });
}
void neuroimg_gifti_close(void *file) {
    std::lock_guard<std::mutex> lock(gifti_mutex);
    delete static_cast<Gifti *>(file);
}
}
