#include "register_types.h"

#include "core/error/error_macros.h"
#include "core/io/file_access.h"
#include "core/io/file_access_pack.h"
#include "core/io/file_access.h"
#include "core/string/print_string.h"
#include <cstring>

#include "gdx_ffi.h"

static const uint32_t GDX_EXPECTED_ABI = 1;

// ---------------------------------------------------------------------------
// FileAccess wrapper around an in-memory buffer (entry data extracted from PCK).
// ---------------------------------------------------------------------------
class FileAccessPackRustMem : public FileAccess {
	Vector<uint8_t> data;
	// FileAccess::get_8()/get_buffer() are const in 4.1; reading mutates the
	// cursor, so these must be mutable.
	mutable uint64_t pos = 0;
	mutable bool eof = false;

public:
	uint32_t _get_unix_permissions(const String &p_file) override { return 0; }
	Error _set_unix_permissions(const String &p_file, uint32_t p_permissions) override { return OK; }
	uint64_t _get_modified_time(const String &p_file) override { return 0; }

	Error open_internal(const String &p_path, int p_mode_flags) override {
		if (p_mode_flags & FileAccess::WRITE) {
			return ERR_UNAVAILABLE;
		}
		pos = 0;
		eof = false;
		return OK;
	}
	bool is_open() const override { return true; }
	String get_path() const override { return path; }
	String get_path_absolute() const override { return path; }

	void seek(uint64_t p_position) override {
		pos = p_position;
		eof = (pos > data.size());
	}
	void seek_end(int64_t p_position) override {
		pos = data.size() + p_position;
		if (pos < 0) pos = 0;
		eof = (pos > data.size());
	}
	uint64_t get_position() const override { return pos; }
	uint64_t get_length() const override { return data.size(); }
	bool eof_reached() const override { return eof; }

	uint8_t get_8() const override {
		if (pos >= data.size()) {
			eof = true;
			return 0;
		}
		return data[pos++];
	}

	uint16_t get_16() const override {
		return (uint16_t(get_8()) << 8) | get_8();
	}

	uint32_t get_32() const override {
		return (uint32_t(get_16()) << 16) | get_16();
	}

	uint64_t get_64() const override {
		return (uint64_t(get_32()) << 32) | get_32();
	}

	double get_double() const override {
		return (double)get_real();
	}

	real_t get_real() const override {
		// Read as float32 (4 bytes)
		if (pos + 4 > data.size()) {
			eof = true;
			return 0.0;
		}
		uint32_t bits = (data[pos] << 24) | (data[pos+1] << 16) | (data[pos+2] << 8) | data[pos+3];
		pos += 4;
		return *(real_t *)&bits;
	}

	uint64_t get_buffer(uint8_t *p_dst, uint64_t p_length) const override {
		uint64_t to_read = p_length;
		if (pos + to_read > data.size()) {
			eof = true;
			to_read = data.size() - pos;
		}
		if (to_read > 0) {
			memcpy(p_dst, data.ptr() + pos, to_read);
		}
		pos += to_read;
		return to_read;
	}

	Error get_error() const override { return eof ? ERR_FILE_EOF : OK; }
	void flush() override {}
	void store_8(uint8_t) override {}
	void store_16(uint16_t) override {}
	void store_32(uint32_t) override {}
	void store_64(uint64_t) override {}
	void store_double(double) override {}
	void store_real(real_t) override {}
	void store_string(const String &) override {}
	void store_csv_line(const Vector<String> &, const String &) override {}
	void store_pascal_string(const String &) override {}
	void store_buffer(const uint8_t *, uint64_t) override {}
	void close() override {}
	bool file_exists(const String &) override { return false; }

private:
	String path;

	friend class PackSourceRust;
	FileAccessPackRustMem(Vector<uint8_t> p_data, String p_path)
		: data(std::move(p_data)), path(std::move(p_path)) {}
};

// ---------------------------------------------------------------------------
// PackSource that delegates PCK parsing/lookup to Rust via gdx_ffi.
// ---------------------------------------------------------------------------
class PackSourceRust : public PackSource {
	struct PckInfo {
		uint64_t rid;
		Vector<uint8_t> data; // full PCK file data (owned)
	};
	HashMap<String, PckInfo> pcks;
	static uint64_t next_rid;

public:
	bool try_open_pack(const String &p_path, bool p_replace_files, uint64_t p_offset) override {
		if (p_offset != 0) {
			ERR_FAIL_V_MSG(false, "gdx_rust: PCK offset loading not supported.");
		}

		Ref<FileAccess> f = FileAccess::open(p_path, FileAccess::READ);
		if (f.is_null()) {
			return false;
		}

		uint64_t len = f->get_length();
		Vector<uint8_t> data;
		data.resize(len);
		f->seek(0);
		uint64_t rd = f->get_buffer(data.ptrw(), len);
		if (rd != len) {
			return false;
		}

		uint64_t rid = next_rid++;
		int rc = gdx_pck_parse(data.ptr(), len, rid);
		if (rc != 0) {
			print_line("gdx_rust: failed to parse PCK: " + p_path);
			return false;
		}

		PckInfo info;
		info.rid = rid;
		info.data = std::move(data);
		pcks[p_path] = std::move(info);
		print_line("gdx_rust: PCK loaded: " + p_path);
		return true;
	}

	Ref<FileAccess> get_file(const String &p_path, PackedData::PackedFile *p_file) override {
		String pack_path = p_file->pack;
		typename HashMap<String, PckInfo>::Iterator E = pcks.find(pack_path);
		if (!E) {
			return Ref<FileAccess>();
		}

		PckInfo &info = E->value;

		// Verify the path exists via Rust lookup.
		PckEntry entry;
		int rc = gdx_pck_lookup(info.rid, (const uint8_t *)p_path.utf8().get_data(), (uintptr_t)p_path.length(), &entry);
		if (rc != 0) {
			return Ref<FileAccess>();
		}

		if (entry.encrypted) {
			print_line("gdx_rust: encrypted PCK entry not yet supported: " + p_path);
			return Ref<FileAccess>();
		}

		// Copy entry data from the PCK memory buffer.
		uint64_t off = p_file->offset;
		uint64_t sz = p_file->size;
		if (off + sz > info.data.size()) {
			return Ref<FileAccess>();
		}

		Vector<uint8_t> entry_data;
		entry_data.resize(sz);
		memcpy(entry_data.ptrw(), info.data.ptr() + off, sz);

		return memnew(FileAccessPackRustMem(std::move(entry_data), p_path));
	}
};

uint64_t PackSourceRust::next_rid = 1;

// ---------------------------------------------------------------------------
// Module init/uninit
// ---------------------------------------------------------------------------

void initialize_gdx_rust_module(ModuleInitializationLevel p_level) {
	if (p_level != MODULE_INITIALIZATION_LEVEL_CORE) {
		return;
	}
	ERR_FAIL_COND_MSG(gdx_abi_version() != GDX_EXPECTED_ABI, "gdx_rust: Rust/C++ ABI version mismatch.");
	int rc = gdx_init();
	ERR_FAIL_COND_MSG(rc != 0, "gdx_rust: gdx_init failed.");
	print_line("gdx_rust: Rust core initialised.");

	// Phase 1: register PCK/FileAccess hooks.
	PackedData *pd = PackedData::get_singleton();
	if (pd) {
		pd->add_pack_source(memnew(PackSourceRust));
		print_line("gdx_rust: PackSourceRust registered.");
	}
}

void uninitialize_gdx_rust_module(ModuleInitializationLevel p_level) {
}
