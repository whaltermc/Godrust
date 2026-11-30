#include "register_types.h"

#include "core/error/error_macros.h"
#include "core/io/file_access.h"
#include "core/io/file_access_pack.h"
#include "core/os/os.h"
#include "core/string/print_string.h"
#include <cstring>

#include "gdx_ffi.h"

// Godot's global script/PCK encryption key (set by the exporter, zero by default).
extern uint8_t script_encryption_key[32];

static const uint32_t GDX_EXPECTED_ABI = 2;

// Route all Rust-side diagnostics (including panic reports) into Godot's log.
static void gdx_rust_log_cb(const char *p_msg) {
	if (p_msg != nullptr) {
		print_line(String::utf8(p_msg));
	}
}

// ---------------------------------------------------------------------------
// FileAccess wrapper reading directly from a Rust-managed buffer (zero-copy).
// ---------------------------------------------------------------------------
class FileAccessPackRust : public FileAccess {
	const uint8_t *data = nullptr;
	uint64_t size = 0;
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
		eof = (pos > size);
	}
	void seek_end(int64_t p_position) override {
		pos = size + p_position;
		if (pos < 0) pos = 0;
		eof = (pos > size);
	}
	uint64_t get_position() const override { return pos; }
	uint64_t get_length() const override { return size; }
	bool eof_reached() const override { return eof; }

	uint8_t get_8() const override {
		if (pos >= size) {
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
		if (pos + 4 > size) {
			eof = true;
			return 0.0;
		}
		uint32_t bits = (data[pos] << 24) | (data[pos+1] << 16) | (data[pos+2] << 8) | data[pos+3];
		pos += 4;
		return *(real_t *)&bits;
	}

	uint64_t get_buffer(uint8_t *p_dst, uint64_t p_length) const override {
		uint64_t to_read = p_length;
		if (pos + to_read > size) {
			eof = true;
			to_read = size - pos;
		}
		if (to_read > 0) {
			memcpy(p_dst, data + pos, to_read);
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
	FileAccessPackRust(const uint8_t *p_data, uint64_t p_size, String p_path)
		: data(p_data), size(p_size), path(std::move(p_path)) {}
};

// ---------------------------------------------------------------------------
// PackSource that delegates PCK parsing/lookup to Rust via gdx_ffi.
// ---------------------------------------------------------------------------
class PackSourceRust : public PackSource {
	struct PckInfo {
		uint64_t rid;
		Vector<uint8_t> data; // full PCK file data (owned) - only for fallback path
		bool key_set = false;
		bool mapped = false;
	};
	HashMap<String, PckInfo> pcks;
	static uint64_t next_rid;

public:
	bool try_open_pack(const String &p_path, bool p_replace_files, uint64_t p_offset) override {
		if (p_offset != 0) {
			ERR_FAIL_V_MSG(false, "gdx_rust: PCK offset loading not supported.");
		}

		// Try mmap-backed path first (zero-copy, no full file read).
		uint64_t rid = next_rid++;
		bool have_key = false;
		for (int i = 0; i < 32; ++i) {
			if (script_encryption_key[i] != 0) {
				have_key = true;
				break;
			}
		}
		if (have_key) {
			gdx_pck_set_key(rid, script_encryption_key, 32);
		}

		CharString cs = p_path.utf8();
		int rc = gdx_pck_open_path((const uint8_t *)cs.get_data(), (uintptr_t)cs.size(), rid);
		if (rc == 0) {
			// Mapped successfully. Enumerate entries and register them.
			PckInfo info;
			info.rid = rid;
			info.key_set = have_key;
			info.mapped = true;
			enumerate_and_register(p_path, info, p_replace_files);
			pcks[p_path] = std::move(info);
			print_line("gdx_rust: PCK loaded (mmap): " + p_path);
			return true;
		}

		// Fallback: read through Godot's FileAccess (for APK assets etc.).
		Ref<FileAccess> f = FileAccess::open(p_path, FileAccess::READ);
		if (f.is_null()) {
			return false;
		}

		uint64_t len = f->get_length();
		// The fallback slurps the whole pack into RAM; that only makes sense
		// for small APK-asset packs. A pack this large means mmap failed and
		// reading it whole would OOM a 3-4 GB Android device — let the stock
		// pack source handle it instead.
		if (len > (1ull << 30)) {
			print_line("gdx_rust: PCK too large for in-memory fallback (" + itos(len) + " bytes), falling through: " + p_path);
			return false;
		}
		Vector<uint8_t> data;
		data.resize(len);
		f->seek(0);
		uint64_t rd = f->get_buffer(data.ptrw(), len);
		if (rd != len) {
			return false;
		}

		if (have_key) {
			gdx_pck_set_key(rid, script_encryption_key, 32);
		}

		rc = gdx_pck_parse(data.ptr(), len, rid);
		if (rc != 0) {
			if (have_key) {
				print_line("gdx_rust: failed to parse PCK (key was set): " + p_path);
			} else {
				print_line("gdx_rust: failed to parse PCK (is it encrypted?): " + p_path);
			}
			return false;
		}

		PckInfo info;
		info.rid = rid;
		info.data = std::move(data);
		info.key_set = have_key;
		info.mapped = false;
		enumerate_and_register(p_path, info, p_replace_files);
		pcks[p_path] = std::move(info);
		print_line("gdx_rust: PCK loaded (fallback): " + p_path);
		return true;
	}

	Ref<FileAccess> get_file(const String &p_path, PackedData::PackedFile *p_file) override {
		String pack_path = p_file->pack;
		typename HashMap<String, PckInfo>::Iterator E = pcks.find(pack_path);
		if (!E) {
			return Ref<FileAccess>();
		}

		PckInfo &info = E->value;
		const uint8_t *ptr = nullptr;
		uint64_t size = 0;

		// Use offset-based lookup (p_file->offset is the absolute image offset
		// we registered with PackedData::add_path).
		int rc = gdx_pck_entry_view_at_offset(
			info.rid,
			p_file->offset,
			(const uint8_t **)&ptr,
			&size);
		if (rc != 0 || ptr == nullptr) {
			return Ref<FileAccess>();
		}

		// For encrypted entries, the Rust side returns the decrypted plaintext
		// and its true size (without encryption header/padding).
		return memnew(FileAccessPackRust(ptr, size, p_path));
	}

private:
	void enumerate_and_register(const String &p_pack_path, const PckInfo &info, bool p_replace_files) {
		int64_t count = gdx_pck_entry_count(info.rid);
		if (count <= 0) {
			return;
		}

		// Two-pass: first get path length, then allocate and fetch.
		for (int64_t i = 0; i < count; ++i) {
			PckEntry entry;
			size_t path_len = 0;
			size_t path_cap = 0;
			int rc = gdx_pck_entry_info(info.rid, i, nullptr, &path_cap, &path_len, &entry);
			if (rc != 0) {
				continue;
			}
			// Allocate buffer for the path.
			Vector<uint8_t> path_buf;
			path_buf.resize(path_len + 1); // +1 for NUL (not written by Rust, but safe)
			rc = gdx_pck_entry_info(info.rid, i, path_buf.ptrw(), &path_cap, &path_len, &entry);
			if (rc != 0) {
				continue;
			}
			String path;
			path.parse_utf8((const char *)path_buf.ptr(), path_len);

			// Compute the absolute offset within the image (what we registered).
			// entry.offset already includes file_base.
			uint64_t abs_offset = entry.offset;

			PackedData::get_singleton()->add_path(
				p_pack_path, path, abs_offset, entry.size, entry.md5, this, p_replace_files, entry.encrypted);
		}
	}
};

uint64_t PackSourceRust::next_rid = 1;

// ---------------------------------------------------------------------------
// Module init/uninit
// ---------------------------------------------------------------------------

static bool gdx_rust_core_ready = false;

void gdx_rust_early_init() {
	if (gdx_rust_core_ready) {
		return;
	}
	gdx_rust_core_ready = true;

	ERR_FAIL_COND_MSG(gdx_abi_version() != GDX_EXPECTED_ABI, "gdx_rust: Rust/C++ ABI version mismatch.");
	int rc = gdx_init();
	ERR_FAIL_COND_MSG(rc != 0, "gdx_rust: gdx_init failed.");
	gdx_set_log_callback(gdx_rust_log_cb);

	// Point the Rust shader disk cache at a writable app-cache directory.
	if (OS::get_singleton() != nullptr) {
		String cache_dir = OS::get_singleton()->get_cache_path().path_join("gdx_shader_cache");
		CharString cs = cache_dir.utf8();
		gdx_shader_set_cache_dir((const uint8_t *)cs.get_data(), (uintptr_t)cs.size());
	}
	print_line("gdx_rust: Rust core initialised.");

	// Register PCK/FileAccess hooks. Insert at FRONT so the zero-copy mmap
	// path takes priority over the stock PackedSourcePCK. This MUST happen
	// before ProjectSettings::setup parses the main pack: module CORE-level
	// init runs after it (main.cpp), and a 100k+-entry pack directory parsed
	// through the Java-backed FileAccess on Android takes minutes instead of
	// seconds. main.cpp calls gdx_rust_early_init() before globals->setup()
	// for exactly this reason; this function stays idempotent.
	PackedData *pd = PackedData::get_singleton();
	if (pd) {
		pd->add_pack_source(memnew(PackSourceRust), true);
		print_line("gdx_rust: PackSourceRust registered (front).");
	}
}

void initialize_gdx_rust_module(ModuleInitializationLevel p_level) {
	if (p_level != MODULE_INITIALIZATION_LEVEL_CORE) {
		return;
	}
	gdx_rust_early_init();
}

void uninitialize_gdx_rust_module(ModuleInitializationLevel p_level) {
}