// SPDX-FileCopyrightText: 2014 Washington University School of Medicine
// SPDX-FileCopyrightText: 2026 Tariq Hattab
// SPDX-FileContributor: Tariq Hattab
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

// Replaces CiftiLib's Common/BinaryFile.cxx, which can overwrite a file. This version accepts UTF-8
// paths and creates a file only at a free path.

#include "BinaryFile.h"
#include "CiftiException.h"
#include "platform_io.h"
#include <algorithm>
#include <cctype>
#include <cerrno>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <filesystem>
#include <memory>
#include <sys/stat.h>
#include <vector>
#include <zlib.h>
#ifdef _WIN32
#include <io.h>
#else
#include <unistd.h>
#endif
static_assert(sizeof(z_off_t) >= sizeof(int64_t), "zlib needs 64-bit file offsets");
namespace cifti {
namespace {
enum class Direction { None, Reading, Writing };
// Decompresses a whole file, which checks its checksums, and returns the decompressed size.
// Like gzread, it ignores other bytes after the last gzip member and accepts a file that is not
// compressed. gzread itself reports a single such byte as damage.
int64_t measure_decompressed_size(int descriptor) {
    std::vector<Bytef> input(1024 * 1024), output(1024 * 1024);
    z_stream inflater = {};
    if (inflateInit2(&inflater, MAX_WBITS + 16) != Z_OK)
        throw CiftiException("zlib could not start");
    std::unique_ptr<z_stream, int (*)(z_streamp)> cleanup(&inflater, inflateEnd);
    int64_t size = 0;
    bool member_complete = false;
    int status = Z_OK;
    inflater.avail_out = 1;
    do {
        // A full output buffer can mean that more output is ready.
        if (inflater.avail_in == 0 && inflater.avail_out != 0) {
            unsigned int count = static_cast<unsigned int>(input.size());
#ifdef _WIN32
            int received = _read(descriptor, input.data(), count);
#else
            ssize_t received = ::read(descriptor, input.data(), count);
#endif
            if (received < 0)
                throw CiftiException(std::strerror(errno));
            if (received == 0)
                break;
            inflater.next_in = input.data();
            inflater.avail_in = static_cast<uInt>(received);
        }
        inflater.next_out = output.data();
        inflater.avail_out = static_cast<uInt>(output.size());
        status = inflate(&inflater, Z_NO_FLUSH);
        size += static_cast<int64_t>(output.size() - inflater.avail_out);
        if (status == Z_STREAM_END) {
            member_complete = true;
            inflateReset(&inflater);
        }
    } while (status == Z_OK || status == Z_BUF_ERROR || status == Z_STREAM_END);
    // A gzip member starts with the bytes 1f 8b (Request for Comments 1952, section 2.3.1).
    bool no_member = status == Z_DATA_ERROR ? inflater.total_in <= 2 : inflater.total_in < 2;
    if (!no_member)
        throw CiftiException(inflater.msg ? inflater.msg : "unexpected end of file");
    if (member_complete)
        return size;
#ifdef _WIN32
    return _lseeki64(descriptor, 0, SEEK_END);
#else
    return lseek(descriptor, 0, SEEK_END);
#endif
}
class NativeFile : public BinaryFile::ImplInterface {
    FILE *stream = nullptr;
    gzFile compressed = nullptr;
    int64_t position = 0;
    // Set only for a compressed file that is open for reading.
    int64_t decompressed_size = -1;
    Direction direction = Direction::None;
    // The C standard (C17, section 7.21.5.3) requires a seek between a read and a write on the same
    // stream.
    void synchronize(Direction next) {
        if (stream && direction != Direction::None && direction != next) {
#ifdef _WIN32
            if (_fseeki64(stream, position, SEEK_SET) != 0)
#else
            if (fseeko(stream, position, SEEK_SET) != 0)
#endif
                fail("File direction change failed:");
        }
        direction = next;
    }
    void fail(const char *operation) const {
        throw CiftiException(AString(operation) + " " + m_fileName + ": " + std::strerror(errno));
    }
    // Creates the stream that later closes the descriptor, or throws and leaves it open.
    void open_stream(int descriptor, const BinaryFile::OpenMode &mode, bool gzip) {
        const bool writing = (mode & BinaryFile::WRITE) != 0;
        if (gzip && !writing) {
            try {
                decompressed_size = measure_decompressed_size(descriptor);
            } catch (const CiftiException &error) {
                throw CiftiException("Decompression failed: " + m_fileName + ": " +
                                     error.whatString());
            }
#ifdef _WIN32
            _lseeki64(descriptor, 0, SEEK_SET);
#else
            lseek(descriptor, 0, SEEK_SET);
#endif
        }
        if (gzip)
            compressed = gzdopen(descriptor, writing ? "wb" : "rb");
        else {
            const char *stream_mode = writing ? ((mode & BinaryFile::READ) ? "r+b" : "wb") : "rb";
#ifdef _WIN32
            stream = _fdopen(descriptor, stream_mode);
#else
            stream = fdopen(descriptor, stream_mode);
#endif
        }
        if (!stream && !compressed)
            fail("Stream creation failed:");
    }

  public:
    void open(const AString &filename, const BinaryFile::OpenMode &mode) override {
        m_fileName = filename;
        bool writing = (mode & BinaryFile::WRITE) != 0;
        bool creating = (mode & BinaryFile::TRUNCATE) != 0;
        bool gzip =
            filename.size() >= 3 && filename[filename.size() - 3] == '.' &&
            std::tolower(static_cast<unsigned char>(filename[filename.size() - 2])) == 'g' &&
            std::tolower(static_cast<unsigned char>(filename.back())) == 'z';
        if (gzip && mode != BinaryFile::READ && mode != BinaryFile::WRITE_TRUNCATE)
            throw CiftiException("Compressed files require sequential read or write mode");
        int flags = writing ? ((mode & BinaryFile::READ) ? O_RDWR : O_WRONLY) : O_RDONLY;
        if (creating)
            flags |= O_CREAT | O_EXCL;
#ifdef _WIN32
        flags |= _O_BINARY | _O_NOINHERIT;
        int descriptor = neuroimg_utf8_open(filename.c_str(), flags, _S_IREAD | _S_IWRITE);
#else
        flags |= O_CLOEXEC;
        int descriptor = ::open(filename.c_str(), flags, 0666);
#endif
        if (descriptor < 0)
            fail("Open failed:");
        try {
            open_stream(descriptor, mode, gzip);
        } catch (...) {
            // Without a stream, nothing else closes the descriptor.
#ifdef _WIN32
            _close(descriptor);
#else
            ::close(descriptor);
#endif
            throw;
        }
    }
    void close() override {
        int status = 0;
        if (stream) {
            FILE *closing = stream;
            stream = nullptr;
            status = std::fclose(closing);
        }
        if (compressed) {
            gzFile closing = compressed;
            compressed = nullptr;
            status = gzclose(closing);
        }
        if (status != 0)
            fail("Close failed:");
    }
    ~NativeFile() override {
        if (stream)
            std::fclose(stream);
        if (compressed)
            gzclose(compressed);
    }
    void seek(const int64_t &offset) override {
        if (position == offset)
            return;
        if (compressed) {
            if (gzseek(compressed, offset, SEEK_SET) != offset)
                fail("Seek failed:");
        }
#ifdef _WIN32
        else if (_fseeki64(stream, offset, SEEK_SET) != 0)
            fail("Seek failed:");
#else
        else if (fseeko(stream, offset, SEEK_SET) != 0)
            fail("Seek failed:");
#endif
        position = offset;
        direction = Direction::None;
    }
    int64_t pos() override { return position; }
    int64_t size() override {
        if (compressed)
            return decompressed_size;
#ifdef _WIN32
        struct _stat64 info;
        if (_fstat64(_fileno(stream), &info) != 0)
            fail("File status failed:");
#else
        struct stat info;
        if (fstat(fileno(stream), &info) != 0)
            fail("File status failed:");
#endif
        return info.st_size;
    }
    void read(void *destination, const int64_t &bytes, int64_t *actual) override {
        synchronize(Direction::Reading);
        int64_t done = 0;
        char *out = static_cast<char *>(destination);
        while (done < bytes) {
            unsigned int count =
                static_cast<unsigned int>(std::min<int64_t>(bytes - done, 64 * 1024 * 1024));
            int64_t received = compressed
                                   ? gzread(compressed, out + done, count)
                                   : static_cast<int64_t>(std::fread(out + done, 1, count, stream));
            if (received < 0 || (!compressed && ferror(stream)))
                fail("Read failed:");
            if (received == 0)
                break;
            done += received;
            position += received;
        }
        if (actual)
            *actual = done;
        else if (done != bytes)
            throw CiftiException("Unexpected end of " + m_fileName);
    }
    void write(const void *source, const int64_t &bytes) override {
        synchronize(Direction::Writing);
        int64_t done = 0;
        const char *in = static_cast<const char *>(source);
        while (done < bytes) {
            unsigned int count =
                static_cast<unsigned int>(std::min<int64_t>(bytes - done, 64 * 1024 * 1024));
            int64_t written = compressed
                                  ? gzwrite(compressed, in + done, count)
                                  : static_cast<int64_t>(std::fwrite(in + done, 1, count, stream));
            if (written <= 0)
                fail("Write failed:");
            done += written;
            position += written;
        }
    }
};
} // namespace
BinaryFile::ImplInterface::~ImplInterface() {}
BinaryFile::BinaryFile(const AString &filename, const OpenMode &mode) {
    m_curMode = NONE;
    open(filename, mode);
}
void BinaryFile::open(const AString &filename, const OpenMode &mode) {
    close();
    if (mode == NONE)
        throw CiftiException("File mode is empty");
    auto file = std::make_shared<NativeFile>();
    file->open(filename, mode);
    m_impl = file;
    m_curMode = mode;
}
void BinaryFile::close() {
    m_curMode = NONE;
    if (m_impl) {
        m_impl->close();
        m_impl.reset();
    }
}
AString BinaryFile::getFilename() const { return m_impl ? m_impl->getFilename() : ""; }
bool BinaryFile::getOpenForRead() { return (m_curMode & READ) != 0; }
bool BinaryFile::getOpenForWrite() { return (m_curMode & WRITE) != 0; }
void BinaryFile::read(void *data, const int64_t &count, int64_t *actual) {
    if (!getOpenForRead() || count < 0)
        throw CiftiException("Invalid file read");
    m_impl->read(data, count, actual);
}
void BinaryFile::write(const void *data, const int64_t &count) {
    if (!getOpenForWrite() || count < 0)
        throw CiftiException("Invalid file write");
    m_impl->write(data, count);
}
void BinaryFile::seek(const int64_t &position) {
    if (!m_impl || position < 0)
        throw CiftiException("Invalid file seek");
    m_impl->seek(position);
}
int64_t BinaryFile::pos() {
    if (!m_impl)
        throw CiftiException("File is closed");
    return m_impl->pos();
}
int64_t BinaryFile::size() {
    if (!m_impl)
        throw CiftiException("File is closed");
    return m_impl->size();
}
} // namespace cifti
