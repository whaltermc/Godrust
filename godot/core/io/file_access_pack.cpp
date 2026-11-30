/*************************************************************************/
/*  file_access_pack.cpp                                                 */
/*************************************************************************/
/*                       This file is part of:                           */
/*                           GODOT ENGINE                                */
/*                      https://godotengine.org                          */
/*************************************************************************/
/* Copyright (c) 2007-2022 Juan Linietsky, Ariel Manzur.                 */
/* Copyright (c) 2014-2022 Godot Engine contributors (cf. AUTHORS.md).   */
/*                                                                       */
/* Permission is hereby granted, free of charge, to any person obtaining */
/* a copy of this software and associated documentation files (the       */
/* "Software"), to deal in the Software without restriction, including   */
/* without limitation the rights to use, copy, modify, merge, publish,   */
/* distribute, sublicense, and/or sell copies of the Software, and to    */
/* permit persons to whom the Software is furnished to do so, subject to */
/* the following conditions:                                             */
/*                                                                       */
/* The above copyright notice and this permission notice shall be        */
/* included in all copies or substantial portions of the Software.       */
/*                                                                       */
/* THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,       */
/* EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF    */
/* MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.*/
/* IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY  */
/* CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,  */
/* TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE     */
/* SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.                */
/*************************************************************************/

#include "file_access_pack.h"

#include "core/io/file_access.h"
#include "core/io/marshalls.h"

void PackedData::_free_packed_dirs(PackedDir *p_dir) {
	for (int i = 0; i < p_dir->subdirs.size(); i++) {
		_free_packed_dirs(p_dir->subdirs[i]);
	}
	memdelete(p_dir);
}

void PackedData::add_pack_source(PackSource *p_source, bool p_front) {
	if (p_source != nullptr) {
		if (p_front) {
			sources.insert(0, p_source);
		} else {
			sources.push_back(p_source);
		}
	}
}

PackedData *PackedData::singleton = nullptr;

PackedData::PackedData() {
	singleton = this;
	root = memnew(PackedDir);

	add_pack_source(memnew(PackedSourcePCK));
}

PackedData::~PackedData() {
	_free_packed_dirs(root);
	for (int i = 0; i < sources.size(); i++) {
		memdelete(sources[i]);
	}
	singleton = nullptr;
}

void PackedData::add_path(const String &p_pkg_path, const String &p_path, uint64_t p_ofs, uint64_t p_size, const uint8_t *p_md5, PackSource *p_src, bool p_replace_files, bool p_encrypted) {
	PackedDir *pd = _find_dir(p_pkg_path, true);
	if (!pd) {
		return;
	}
	PackedFile pf;
	pf.offset = p_ofs;
	pf.size = p_size;
	if (p_md5) {
		for (int i = 0; i < 16; i++) {
			pf.md5[i] = p_md5[i];
		}
	} else {
		for (int i = 0; i < 16; i++) {
			pf.md5[i] = 0;
		}
	}
	pf.pack = p_src;
	pf.encrypted = p_encrypted;

	if (!p_replace_files && pd->files.has(p_path)) {
		return;
	}
	pd->files.insert(p_path, pf);
}

Ref<FileAccess> PackedData::try_open_path(const String &p_path) {
	if (disabled) {
		return Ref<FileAccess>();
	}

	for (int i = 0; i < sources.size(); i++) {
		Ref<FileAccess> f = sources[i]->try_open_pack(p_path);
		if (f.is_valid()) {
			return f;
		}
	}
	return Ref<FileAccess>();
}

Error PackedData::add_pack(const String &p_path, bool p_replace_files, uint64_t p_offset) {
	Error err;
	Ref<FileAccess> f = FileAccess::open(p_path, FileAccess::READ, &err);
	if (err) {
		return err;
	}

	// Header structure:
	// 4 bytes: magic
	// 4 bytes: version
	// 4 bytes: major
	// 4 bytes: minor
	// 4 bytes: patch
	// 4 bytes: pack_flags
	// 8 bytes: file_base
	// 16 bytes: reserved
	// 4 bytes: file_count

	f->seek(0);

	uint32_t magic = f->get_32();
	if (magic != 0x47445043) { // "GDPK"
		return ERR_FILE_CORRUPT;
	}

	uint32_t format_version = f->get_32();
	if (format_version != 1) {
		return ERR_FILE_UNRECOGNIZED;
	}

	// Skip version numbers
	f->seek(f->get_position() + 12);

	uint32_t pack_flags = f->get_32();
	f->seek(f->get_position() + 8 + 16);

	uint32_t file_count = f->get_32();

	if (file_count == 0) {
		return ERR_FILE_CORRUPT;
	}

	// Read file list
	for (uint32_t i = 0; i < file_count; i++) {
		uint32_t path_len = f->get_32();
		String path = f->get_string(path_len);
		uint64_t offset = f->get_64();
		uint64_t size = f->get_64();
		uint8_t md5[16];
		for (int j = 0; j < 16; j++) {
			md5[j] = f->get_8();
		}
		uint32_t flags = f->get_32();
		bool encrypted = flags & 1;

		add_path("", path, offset + p_offset, size, md5, nullptr, p_replace_files, encrypted);
	}

	return OK;
}

PackSource::~PackSource() {
}

PackedSourcePCK::~PackedSourcePCK() {
	if (file) {
		file->close();
		memdelete(file);
	}
}

Ref<FileAccess> PackedSourcePCK::try_open_pack(const String &p_path) {
	PackedFile *pf = packed_data->get_file(p_path);
	if (!pf || pf->pack != this) {
		return Ref<FileAccess>();
	}

	Ref<FileAccessPack> fa;
	fa.instantiate();
	fa->_open(packed_data, pf);
	return fa;
}

void FileAccessPack::_open(PackedData *p_packed_data, PackedFile *p_file) {
	packed_data = p_packed_data;
	file = p_file;
	position = 0;
}

uint8_t FileAccessPack::get_8() const {
	ERR_FAIL_COND_V(!file, 0);
	ERR_FAIL_COND_V(position >= file->size, 0);
	Ref<FileAccess> f = file->pack->get_file();
	ERR_FAIL_COND_V(f.is_null(), 0);
	f->seek(file->offset + position);
	uint8_t ret = f->get_8();
	position++;
	return ret;
}

uint64_t FileAccessPack::get_buffer(uint8_t *p_dst, uint64_t p_length) const {
	ERR_FAIL_COND_V(!file, 0);
	ERR_FAIL_COND_V(position >= file->size, 0);
	Ref<FileAccess> f = file->pack->get_file();
	ERR_FAIL_COND_V(f.is_null(), 0);
	uint64_t to_read = MIN(p_length, file->size - position);
	f->seek(file->offset + position);
	f->get_buffer(p_dst, to_read);
	position += to_read;
	return to_read;
}

void FileAccessPack::seek(uint64_t p_position) {
	ERR_FAIL_COND(!file);
	position = MIN(p_position, file->size);
}

void FileAccessPack::seek_end(int64_t p_position) {
	ERR_FAIL_COND(!file);
	seek(file->size + p_position);
}

uint64_t FileAccessPack::get_position() const {
	return position;
}

uint64_t FileAccessPack::get_len() const {
	ERR_FAIL_COND_V(!file, 0);
	return file->size;
}

bool FileAccessPack::eof_reached() const {
	ERR_FAIL_COND_V(!file, true);
	return position >= file->size;
}

FileAccessPack::FileAccessPack() {
	file = nullptr;
	packed_data = nullptr;
	position = 0;
}
