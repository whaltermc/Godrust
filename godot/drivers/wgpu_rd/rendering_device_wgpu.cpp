/**************************************************************************/
/*  rendering_device_wgpu.cpp                                             */
/**************************************************************************/
/*                         This file is part of the Godrust project.      */
/*                                                                        */
/* RenderingDevice implementation backed by wgpu through the gdx_ffi      */
/* Rust crate. The C++ side keeps resource registries and records draw    */
/* and compute command streams; each list end submits one stream that the */
/* Rust side replays as wgpu passes on the frame encoder.                 */
/**************************************************************************/

#include "rendering_device_wgpu.h"

#include "core/config/project_settings.h"
#include "core/error/error_macros.h"
#include "core/os/os.h"
#include "core/string/ustring.h"

#include <string.h>

// Godot 4.1.4 enum values used when talking to the FFI (kept local so the
// driver compiles against the exact header it ships with).
#define RD_TEXUSAGE_SAMPLING 1
#define RD_TEXUSAGE_COLOR_ATTACHMENT 2
#define RD_TEXUSAGE_DEPTH_STENCIL_ATTACHMENT 4
#define RD_TEXUSAGE_STORAGE 8
#define RD_TEXUSAGE_STORAGE_ATOMIC 16
#define RD_TEXUSAGE_COPY_SRC 32
#define RD_TEXUSAGE_COPY_DST 64
#define RD_TEXUSAGE_INPUT_ATTACHMENT 128

#define RD_BUFUSAGE_VERTEX 1
#define RD_BUFUSAGE_INDEX 2
#define RD_BUFUSAGE_UNIFORM 4
#define RD_BUFUSAGE_STORAGE 8
#define RD_BUFUSAGE_COPY_SRC 16
#define RD_BUFUSAGE_COPY_DST 32
#define RD_BUFUSAGE_INDIRECT 64

#define RD_IDXBUF_FORMAT_UINT16 0
#define RD_IDXBUF_FORMAT_UINT32 1

#define GDX_MAGIC 0x47535731u // "GWS1"

// Nested RenderingDevice types are not visible in out-of-class definitions.
typedef RenderingDevice::FramebufferFormatID FramebufferFormatID;
typedef RenderingDevice::DrawListID DrawListID;
typedef RenderingDevice::ComputeListID ComputeListID;
typedef RenderingDevice::VertexFormatID VertexFormatID;
typedef RenderingDevice::TextureSamples TextureSamples;
typedef RenderingDevice::DataFormat DataFormat;
typedef RenderingDevice::TextureType TextureType;
typedef RenderingDevice::TextureSliceType TextureSliceType;
typedef RenderingDevice::IndexBufferFormat IndexBufferFormat;
typedef RenderingDevice::InitialAction InitialAction;
typedef RenderingDevice::FinalAction FinalAction;
typedef RenderingDevice::RenderPrimitive RenderPrimitive;
typedef RenderingDevice::BarrierMask BarrierMask;
typedef RenderingDevice::StorageBufferUsage StorageBufferUsage;
typedef RenderingDevice::PipelineDynamicStateFlags PipelineDynamicStateFlags;
typedef RenderingDevice::Features Features;
typedef RenderingDevice::Limit Limit;
typedef RenderingDevice::MemoryType MemoryType;
typedef RenderingDevice::DriverResource DriverResource;
typedef RenderingDevice::DeviceType DeviceType;
typedef RenderingDevice::AttachmentFormat AttachmentFormat;
typedef RenderingDevice::FramebufferPass FramebufferPass;
typedef RenderingDevice::VertexAttribute VertexAttribute;
typedef RenderingDevice::Uniform Uniform;
typedef RenderingDevice::SamplerState SamplerState;
typedef RenderingDevice::PipelineRasterizationState PipelineRasterizationState;
typedef RenderingDevice::PipelineMultisampleState PipelineMultisampleState;
typedef RenderingDevice::PipelineDepthStencilState PipelineDepthStencilState;
typedef RenderingDevice::PipelineColorBlendState PipelineColorBlendState;
typedef RenderingDevice::PipelineSpecializationConstant PipelineSpecializationConstant;
typedef RenderingDevice::ShaderStageSPIRVData ShaderStageSPIRVData;
typedef RenderingDevice::InvalidationCallback InvalidationCallback;

RenderingDeviceWgpu::RenderingDeviceWgpu() {
}

RenderingDeviceWgpu::~RenderingDeviceWgpu() {
	gdx_rd_destroy();
}

Error RenderingDeviceWgpu::initialize(uint32_t p_width, uint32_t p_height, void *p_native_window) {
	uint32_t err = gdx_rd_init(1 /* GDX_RD_PLATFORM_ANDROID */, p_native_window, p_width, p_height);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: gdx_rd_init failed (%d)", err));
		return ERR_CANT_CREATE;
	}

	uint32_t w = 0;
	uint32_t h = 0;
	gdx_rd_screen_size(&w, &h);
	main_screen_width = w ? w : p_width;
	main_screen_height = h ? h : p_height;

	// Register the screen swapchain format as a framebuffer format so
	// draw_list_begin_for_screen has a valid format to report.
	Vector<AttachmentFormat> screen_attachments;
	AttachmentFormat at;
	at.format = (DataFormat)gdx_rd_screen_format_id();
	at.samples = TEXTURE_SAMPLES_1;
	at.usage_flags = RD_TEXUSAGE_COLOR_ATTACHMENT | RD_TEXUSAGE_INPUT_ATTACHMENT;
	screen_attachments.push_back(at);
	screen_framebuffer_format = framebuffer_format_create(screen_attachments);

	return OK;
}

void RenderingDeviceWgpu::set_main_screen_size(uint32_t p_width, uint32_t p_height) {
	main_screen_width = p_width;
	main_screen_height = p_height;
	gdx_rd_resize_screen(p_width, p_height);
}

/* Stream recording helpers (little-endian, mirrors rust commands.rs). */

void RenderingDeviceWgpu::stream_put(Vector<uint8_t> &r_stream, uint16_t p_opcode, const void *p_payload, uint16_t p_payload_size) {
	const uint8_t hdr[4] = {
		(uint8_t)(p_opcode & 0xFF),
		(uint8_t)(p_opcode >> 8),
		(uint8_t)(p_payload_size & 0xFF),
		(uint8_t)(p_payload_size >> 8),
	};
	r_stream.append(hdr[0]);
	r_stream.append(hdr[1]);
	r_stream.append(hdr[2]);
	r_stream.append(hdr[3]);
	if (p_payload_size > 0 && p_payload != nullptr) {
		const uint8_t *b = (const uint8_t *)p_payload;
		for (uint32_t i = 0; i < p_payload_size; i++) {
			r_stream.append(b[i]);
		}
	}
}

static void s_put32(Vector<uint8_t> &r, uint32_t v) {
	for (int i = 0; i < 4; i++) {
		r.append((uint8_t)((v >> (8 * i)) & 0xFF));
	}
}

static void s_put16(Vector<uint8_t> &r, uint16_t v) {
	r.append((uint8_t)(v & 0xFF));
	r.append((uint8_t)(v >> 8));
}

static void s_cmd16(Vector<uint8_t> &r, uint16_t op, uint16_t size) {
	s_put16(r, op);
	s_put16(r, size);
}

static void s_put64(Vector<uint8_t> &r, uint64_t v) {
	for (int i = 0; i < 8; i++) {
		r.append((uint8_t)((v >> (8 * i)) & 0xFF));
	}
}

static void s_putf32(Vector<uint8_t> &r, float v) {
	uint32_t bits;
	memcpy(&bits, &v, 4);
	s_put32(r, bits);
}

void RenderingDeviceWgpu::stream_begin(GdxRdDrawListParams &r_params, RID p_fb, FramebufferFormatID p_fb_format) {
	memset(&r_params, 0, sizeof(r_params));
	r_params.fb_id = p_fb.is_valid() ? p_fb.get_id() : 0;
	current_draw_list = DrawList();
	current_draw_list.framebuffer = p_fb;
	current_draw_list.fb_format = p_fb_format;
	current_draw_list.params = r_params;
	current_draw_list.open = true;
}

Error RenderingDeviceWgpu::finish_draw_list(GdxRdDrawListParams &p_params, Vector<uint8_t> &p_stream) {
	uint32_t err = gdx_rd_draw_list_execute(&p_params, p_stream.ptr(), p_stream.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: draw list execute failed (%d)", err));
		return ERR_BUG;
	}
	return OK;
}

/* Texture */

RID RenderingDeviceWgpu::texture_create(const TextureFormat &p_format, const TextureView &p_view, const Vector<Vector<uint8_t>> &p_data) {
	GdxRdTextureFormat fmt;
	memset(&fmt, 0, sizeof(fmt));
	fmt.width = p_format.width;
	fmt.height = p_format.height;
	fmt.depth = p_format.depth;
	fmt.layers = p_format.array_layers;
	fmt.mipmaps = p_format.mipmaps;
	fmt.format = (uint32_t)p_format.format;
	fmt.texture_type = (uint32_t)p_format.texture_type;
	fmt.samples = (uint32_t)p_format.samples;
	fmt.usage_bits = p_format.usage_bits;

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_texture_create(rid.get_id(), &fmt, nullptr, 0);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: texture_create failed (%d) format=%d", err, (int)p_format.format));
		return RID();
	}

	TextureInfo info;
	info.format = p_format.format;
	info.samples = p_format.samples;
	info.usage = p_format.usage_bits;
	info.layers = p_format.array_layers;
	info.mipmaps = p_format.mipmaps;
	textures[rid] = info;

	if (p_data.size() > 0) {
		Vector<uint8_t> blob;
		for (int i = 0; i < p_data.size(); i++) {
			blob.append_array(p_data[i]);
		}
		if (blob.size() > 0) {
			Error e = texture_update(rid, 0, blob);
			if (e != OK) {
				textures.erase(rid);
				gdx_rd_free(GDX_RD_RESOURCE_TEXTURE, rid.get_id());
				return RID();
			}
		}
	}

	if (p_view.format_override != DATA_FORMAT_MAX ||
			p_view.swizzle_r != TEXTURE_SWIZZLE_IDENTITY ||
			p_view.swizzle_g != TEXTURE_SWIZZLE_IDENTITY ||
			p_view.swizzle_b != TEXTURE_SWIZZLE_IDENTITY ||
			p_view.swizzle_a != TEXTURE_SWIZZLE_IDENTITY) {
		if (p_view.format_override != DATA_FORMAT_MAX ||
				p_view.swizzle_r != TEXTURE_SWIZZLE_R ||
				p_view.swizzle_g != TEXTURE_SWIZZLE_G ||
				p_view.swizzle_b != TEXTURE_SWIZZLE_B ||
				p_view.swizzle_a != TEXTURE_SWIZZLE_A) {
			WARN_PRINT("RenderingDeviceWgpu: non-default texture view format/swizzle is ignored");
		}
	}

	return rid;
}

RID RenderingDeviceWgpu::texture_create_shared(const TextureView &p_view, RID p_with_texture) {
	GdxRdTextureView view;
	memset(&view, 0, sizeof(view));
	view.format = p_view.format_override == DATA_FORMAT_MAX ? GDX_RD_FORMAT_ID_SAME : (uint32_t)p_view.format_override;
	view.swizzle_r = (uint32_t)p_view.swizzle_r;
	view.swizzle_g = (uint32_t)p_view.swizzle_g;
	view.swizzle_b = (uint32_t)p_view.swizzle_b;
	view.swizzle_a = (uint32_t)p_view.swizzle_a;
	view.base_layer = 0;
	view.base_mip = 0;
	view.layers = 0;
	view.mipmaps = 0;

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_texture_create_shared(rid.get_id(), p_with_texture.get_id(), &view);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: texture_create_shared failed (%d)", err));
		return RID();
	}
	TextureInfo info = textures[p_with_texture];
	info.shared = true;
	textures[rid] = info;
	return rid;
}

RID RenderingDeviceWgpu::texture_create_from_extension(TextureType p_type, DataFormat p_format, TextureSamples p_samples, uint64_t p_flags, uint64_t p_image, uint64_t p_width, uint64_t p_height, uint64_t p_depth, uint64_t p_layers) {
	// No external image interop in wgpu.
	return RID();
}

RID RenderingDeviceWgpu::texture_create_shared_from_slice(const TextureView &p_view, RID p_with_texture, uint32_t p_layer, uint32_t p_mipmap, uint32_t p_mipmaps, TextureSliceType p_slice_type, uint32_t p_layers) {
	GdxRdTextureView view;
	memset(&view, 0, sizeof(view));
	view.format = p_view.format_override == DATA_FORMAT_MAX ? GDX_RD_FORMAT_ID_SAME : (uint32_t)p_view.format_override;
	view.swizzle_r = (uint32_t)p_view.swizzle_r;
	view.swizzle_g = (uint32_t)p_view.swizzle_g;
	view.swizzle_b = (uint32_t)p_view.swizzle_b;
	view.swizzle_a = (uint32_t)p_view.swizzle_a;
	view.base_layer = p_layer;
	view.base_mip = p_mipmap;
	view.layers = p_layers;
	view.mipmaps = p_mipmaps;

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_texture_create_shared(rid.get_id(), p_with_texture.get_id(), &view);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: texture_create_shared_from_slice failed (%d)", err));
		return RID();
	}
	TextureInfo info = textures[p_with_texture];
	info.shared = true;
	if (p_layers > 0) {
		info.layers = p_layers;
	}
	info.mipmaps = p_mipmaps;
	textures[rid] = info;
	return rid;
}

Error RenderingDeviceWgpu::texture_update(RID p_texture, uint32_t p_layer, const Vector<uint8_t> &p_data, BitField<BarrierMask> p_post_barrier) {
	TextureInfo *info = textures.getptr(p_texture);
	ERR_FAIL_COND_V_MSG(!info, ERR_INVALID_PARAMETER, "texture_update: invalid texture");
	TextureInfo ti = *info;

	uint32_t w = 0, h = 0, d = 0, layers = 0, mips = 0, fmt = 0;
	if (gdx_rd_texture_info(p_texture.get_id(), &w, &h, &d, &layers, &mips, &fmt) != 0) {
		return ERR_INVALID_DATA;
	}
	bool is_3d = layers == 1 && d > 1;

	uint64_t offset = 0;
	for (uint32_t mip = 0; mip < ti.mipmaps; mip++) {
		uint64_t mip_total = gdx_rd_texture_data_size(p_texture.get_id(), mip);
		if (mip_total == 0) {
			return ERR_INVALID_DATA;
		}
		uint64_t mip_size = is_3d ? mip_total : (mip_total / MAX(1u, ti.layers));
		if (offset + mip_size > (uint64_t)p_data.size()) {
			return ERR_INVALID_DATA;
		}
		uint32_t mw = MAX(1u, w >> mip);
		uint32_t mh = MAX(1u, h >> mip);
		uint32_t depth_mip = MAX(1u, d >> mip);
		uint32_t md = is_3d ? depth_mip : 1;
		uint32_t layer = is_3d ? 0 : p_layer;
		uint32_t err = gdx_rd_texture_update(
				p_texture.get_id(),
				p_data.ptr() + offset, (size_t)mip_size,
				0, 0, layer, mw, mh, md, mip, layer);
		if (err != 0) {
			ERR_PRINT(vformat("RenderingDeviceWgpu: texture_update mip %d failed (%d)", mip, err));
			return ERR_INVALID_DATA;
		}
		offset += mip_size;
	}
	return OK;
}

Vector<uint8_t> RenderingDeviceWgpu::texture_get_data(RID p_texture, uint32_t p_layer) {
	Vector<uint8_t> ret;
	TextureInfo *info = textures.getptr(p_texture);
	ERR_FAIL_COND_V_MSG(!info, ret, "texture_get_data: invalid texture");
	TextureInfo ti = *info;
	for (uint32_t mip = 0; mip < ti.mipmaps; mip++) {
		uint64_t mip_total = gdx_rd_texture_data_size(p_texture.get_id(), mip);
		if (mip_total == 0) {
			return Vector<uint8_t>();
		}
		bool is_3d = false;
		{
			uint32_t w = 0, h = 0, d = 0, layers = 0, mips = 0, fmt = 0;
			if (gdx_rd_texture_info(p_texture.get_id(), &w, &h, &d, &layers, &mips, &fmt) != 0) {
				return Vector<uint8_t>();
			}
			is_3d = layers == 1 && d > 1;
		}
		uint64_t mip_size = is_3d ? mip_total : (mip_total / MAX(1u, ti.layers));
		int base = ret.size();
		ret.resize(base + (int)mip_size);
		uint32_t err = gdx_rd_texture_get_data(p_texture.get_id(), mip, p_layer, ret.ptrw() + base, (size_t)mip_size);
		if (err != 0) {
			ERR_PRINT(vformat("RenderingDeviceWgpu: texture_get_data mip %d failed (%d)", mip, err));
			return Vector<uint8_t>();
		}
	}
	return ret;
}

bool RenderingDeviceWgpu::texture_is_format_supported_for_usage(DataFormat p_format, BitField<RenderingDevice::TextureUsageBits> p_usage) const {
	// The Rust side rejects unsupported formats at creation time.
	return true;
}

bool RenderingDeviceWgpu::texture_is_shared(RID p_texture) {
	TextureInfo *info = textures.getptr(p_texture);
	return info ? info->shared : false;
}

bool RenderingDeviceWgpu::texture_is_valid(RID p_texture) {
	return textures.has(p_texture);
}

Size2i RenderingDeviceWgpu::texture_size(RID p_texture) {
	uint32_t w = 0, h = 0, d = 0, layers = 0, mips = 0, fmt = 0;
	if (textures.has(p_texture) && gdx_rd_texture_info(p_texture.get_id(), &w, &h, &d, &layers, &mips, &fmt) == 0) {
		return Size2i((int)w, (int)h);
	}
	return Size2i();
}

uint64_t RenderingDeviceWgpu::texture_get_native_handle(RID p_texture) {
	return 0;
}

Error RenderingDeviceWgpu::texture_copy(RID p_from_texture, RID p_to_texture, const Vector3 &p_from, const Vector3 &p_to, const Vector3 &p_size, uint32_t p_src_mipmap, uint32_t p_dst_mipmap, uint32_t p_src_layer, uint32_t p_dst_layer, BitField<BarrierMask> p_post_barrier) {
	ERR_FAIL_COND_V(!textures.has(p_from_texture) || !textures.has(p_to_texture), ERR_INVALID_PARAMETER);
	uint32_t err = gdx_rd_texture_copy(
			p_from_texture.get_id(), p_to_texture.get_id(),
			(uint32_t)p_from.x, (uint32_t)p_from.y, (uint32_t)p_from.z,
			(uint32_t)p_to.x, (uint32_t)p_to.y, (uint32_t)p_to.z,
			(uint32_t)p_size.x, (uint32_t)p_size.y, (uint32_t)p_size.z,
			p_src_mipmap, p_dst_mipmap, p_src_layer, p_dst_layer);
	return err == 0 ? OK : ERR_INVALID_PARAMETER;
}

Error RenderingDeviceWgpu::texture_clear(RID p_texture, const Color &p_color, uint32_t p_base_mipmap, uint32_t p_mipmaps, uint32_t p_base_layer, uint32_t p_layers, BitField<BarrierMask> p_post_barrier) {
	ERR_FAIL_COND_V(!textures.has(p_texture), ERR_INVALID_PARAMETER);
	uint32_t err = gdx_rd_texture_clear(p_texture.get_id(), p_color.r, p_color.g, p_color.b, p_color.a,
			p_base_mipmap, p_mipmaps, p_base_layer, p_layers);
	return err == 0 ? OK : ERR_INVALID_PARAMETER;
}

Error RenderingDeviceWgpu::texture_resolve_multisample(RID p_from_texture, RID p_to_texture, BitField<BarrierMask> p_post_barrier) {
	ERR_FAIL_COND_V(!textures.has(p_from_texture) || !textures.has(p_to_texture), ERR_INVALID_PARAMETER);
	uint32_t err = gdx_rd_texture_resolve_multisample(p_from_texture.get_id(), p_to_texture.get_id());
	return err == 0 ? OK : ERR_INVALID_PARAMETER;
}

/* Framebuffer */

FramebufferFormatID RenderingDeviceWgpu::framebuffer_format_create(const Vector<AttachmentFormat> &p_format, uint32_t p_view_count) {
	if (p_view_count > 1) {
		ERR_PRINT("RenderingDeviceWgpu: multiview framebuffers are not supported");
		return INVALID_ID;
	}
	if (p_format.is_empty()) {
		return framebuffer_format_create_empty();
	}

	TextureSamples samples = TEXTURE_SAMPLES_1;
	for (int i = 0; i < p_format.size(); i++) {
		if (p_format[i].format != AttachmentFormat::UNUSED_ATTACHMENT) {
			samples = p_format[i].samples;
			break;
		}
	}

	LocalVector<GdxRdAttachmentFormat> atts;
	for (int i = 0; i < p_format.size(); i++) {
		GdxRdAttachmentFormat a;
		if (p_format[i].format == AttachmentFormat::UNUSED_ATTACHMENT) {
			a.format = 0xFFFFFFFFu;
			a.samples = (uint32_t)TEXTURE_SAMPLES_1;
			a.usage_flags = 0;
		} else {
			a.format = (uint32_t)p_format[i].format;
			a.samples = (uint32_t)p_format[i].samples;
			a.usage_flags = p_format[i].usage_flags;
		}
		atts.push_back(a);
	}

	uint64_t id = next_rid();
	uint32_t err = gdx_rd_fb_format_create(id, atts.ptr(), (uint32_t)atts.size(), 0xFFFFFFFFu);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: framebuffer_format_create failed (%d)", err));
		return INVALID_ID;
	}

	FramebufferFormatInfo fi;
	fi.attachments = p_format;
	fi.samples = samples;
	framebuffer_formats.insert(id, fi);
	return (FramebufferFormatID)id;
}

FramebufferFormatID RenderingDeviceWgpu::framebuffer_format_create_multipass(const Vector<AttachmentFormat> &p_attachments, const Vector<FramebufferPass> &p_passes, uint32_t p_view_count) {
	// Treat as single pass; multipass render graphs are not used by the
	// stock Forward+/Mobile renderers.
	return framebuffer_format_create(p_attachments, p_view_count);
}

FramebufferFormatID RenderingDeviceWgpu::framebuffer_format_create_empty(TextureSamples p_samples) {
	// Empty (attachmentless) framebuffers are not used by the stock renderers.
	return INVALID_ID;
}

TextureSamples RenderingDeviceWgpu::framebuffer_format_get_texture_samples(FramebufferFormatID p_format, uint32_t p_pass) {
	FramebufferFormatInfo *fi = framebuffer_formats.getptr((uint64_t)p_format);
	return fi ? fi->samples : TEXTURE_SAMPLES_1;
}

RID RenderingDeviceWgpu::framebuffer_create(const Vector<RID> &p_texture_attachments, FramebufferFormatID p_format_check, uint32_t p_view_count) {
	if (p_view_count > 1) {
		ERR_PRINT("RenderingDeviceWgpu: multiview framebuffers are not supported");
		return RID();
	}
	if (p_texture_attachments.is_empty()) {
		return framebuffer_create_empty(Size2i(), TEXTURE_SAMPLES_1, p_format_check);
	}

	FramebufferFormatID format = p_format_check;
	if (format == INVALID_ID || framebuffer_formats.getptr((uint64_t)format) == nullptr) {
		Vector<AttachmentFormat> atts;
		for (int i = 0; i < p_texture_attachments.size(); i++) {
			AttachmentFormat a;
			TextureInfo *info = textures.getptr(p_texture_attachments[i]);
			ERR_FAIL_COND_V_MSG(!info, RID(), "framebuffer_create: invalid texture attachment");
			a.format = info->format;
			a.samples = info->samples;
			a.usage_flags = info->usage;
			atts.push_back(a);
		}
		format = framebuffer_format_create(atts);
		ERR_FAIL_COND_V(format == INVALID_ID, RID());
	}

	LocalVector<uint64_t> tex_ids;
	for (int i = 0; i < p_texture_attachments.size(); i++) {
		ERR_FAIL_COND_V_MSG(!textures.has(p_texture_attachments[i]), RID(), "framebuffer_create: invalid texture attachment");
		tex_ids.push_back(p_texture_attachments[i].get_id());
	}

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_fb_create(rid.get_id(), (uint64_t)format, tex_ids.ptr(), (uint32_t)tex_ids.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: framebuffer_create failed (%d)", err));
		return RID();
	}

	FramebufferInfo fb;
	fb.textures = p_texture_attachments;
	fb.format = format;
	framebuffers[rid] = fb;
	return rid;
}

RID RenderingDeviceWgpu::framebuffer_create_multipass(const Vector<RID> &p_texture_attachments, const Vector<FramebufferPass> &p_passes, FramebufferFormatID p_format_check, uint32_t p_view_count) {
	return framebuffer_create(p_texture_attachments, p_format_check, p_view_count);
}

RID RenderingDeviceWgpu::framebuffer_create_empty(const Size2i &p_size, TextureSamples p_samples, FramebufferFormatID p_format_check) {
	// Not used by the stock renderers; unsupported.
	return RID();
}

bool RenderingDeviceWgpu::framebuffer_is_valid(RID p_framebuffer) const {
	return framebuffers.has(p_framebuffer);
}

void RenderingDeviceWgpu::framebuffer_set_invalidation_callback(RID p_framebuffer, InvalidationCallback p_callback, void *p_userdata) {
	// Not needed: wgpu framebuffers never get invalidated behind the caller.
}

FramebufferFormatID RenderingDeviceWgpu::framebuffer_get_format(RID p_framebuffer) {
	FramebufferInfo *fb = framebuffers.getptr(p_framebuffer);
	ERR_FAIL_COND_V_MSG(!fb, INVALID_ID, "framebuffer_get_format: invalid framebuffer");
	return fb->format;
}

/* Sampler */

RID RenderingDeviceWgpu::sampler_create(const SamplerState &p_state) {
	GdxRdSamplerState s;
	memset(&s, 0, sizeof(s));
	s.min_filter = (uint32_t)p_state.min_filter;
	s.mag_filter = (uint32_t)p_state.mag_filter;
	s.mipmap_filter = (uint32_t)p_state.mip_filter;
	s.repeat_u = (uint32_t)p_state.repeat_u;
	s.repeat_v = (uint32_t)p_state.repeat_v;
	s.repeat_w = (uint32_t)p_state.repeat_w;
	s.compare_op = (uint32_t)p_state.compare_op;
	s.lod_min = p_state.min_lod;
	s.lod_max = p_state.max_lod;

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_sampler_create(rid.get_id(), &s);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: sampler_create failed (%d)", err));
		return RID();
	}
	return rid;
}

bool RenderingDeviceWgpu::sampler_is_format_supported_for_filter(DataFormat p_format, SamplerFilter p_sampler_filter) const {
	return true;
}

/* Vertex */

RID RenderingDeviceWgpu::vertex_buffer_create(uint32_t p_size_bytes, const Vector<uint8_t> &p_data, bool p_use_as_storage) {
	uint32_t usage = RD_BUFUSAGE_VERTEX | RD_BUFUSAGE_COPY_DST | (p_use_as_storage ? (RD_BUFUSAGE_STORAGE | RD_BUFUSAGE_COPY_SRC) : 0);
	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_buffer_create(rid.get_id(), p_size_bytes ? p_size_bytes : (uint64_t)p_data.size(), usage,
			p_data.ptr(), (size_t)p_data.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: vertex_buffer_create failed (%d)", err));
		return RID();
	}
	BufferInfo bi;
	bi.size = p_size_bytes ? p_size_bytes : (uint64_t)p_data.size();
	bi.usage = usage;
	buffers[rid] = bi;
	return rid;
}

RenderingDevice::VertexFormatID RenderingDeviceWgpu::vertex_format_create(const Vector<VertexAttribute> &p_vertex_formats) {
	uint64_t id = next_rid();
	VertexFormatInfo fi;
	fi.attributes = p_vertex_formats;
	vertex_formats.insert(RID::from_uint64(id), fi);

	LocalVector<GdxRdVertexAttribute> attrs;
	for (int i = 0; i < p_vertex_formats.size(); i++) {
		GdxRdVertexAttribute a;
		a.location = p_vertex_formats[i].location;
		a.offset = p_vertex_formats[i].offset;
		a.format = (uint32_t)p_vertex_formats[i].format;
		a.stride = p_vertex_formats[i].stride;
		attrs.push_back(a);
	}
	uint32_t err = gdx_rd_vertex_format_create(id, attrs.ptr(), (uint32_t)attrs.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: vertex_format_create failed (%d)", err));
		return INVALID_ID;
	}
	return (VertexFormatID)id;
}

RID RenderingDeviceWgpu::vertex_array_create(uint32_t p_vertex_count, VertexFormatID p_vertex_format, const Vector<RID> &p_src_buffers, const Vector<uint64_t> &p_offsets) {
	LocalVector<uint64_t> buf_ids;
	Vector<uint64_t> offsets;
	for (int i = 0; i < p_src_buffers.size(); i++) {
		ERR_FAIL_COND_V_MSG(!buffers.has(p_src_buffers[i]), RID(), "vertex_array_create: invalid buffer");
		buf_ids.push_back(p_src_buffers[i].get_id());
		uint64_t off = i < p_offsets.size() ? p_offsets[i] : 0;
		offsets.push_back(off);
	}
	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_vertex_array_create(rid.get_id(), (uint64_t)p_vertex_format, buf_ids.ptr(), offsets.ptr(), (uint32_t)buf_ids.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: vertex_array_create failed (%d)", err));
		return RID();
	}
	VertexArrayInfo va;
	va.buffers = p_src_buffers;
	va.offsets = offsets;
	vertex_arrays[rid] = va;
	return rid;
}

RID RenderingDeviceWgpu::index_buffer_create(uint32_t p_size_indices, IndexBufferFormat p_format, const Vector<uint8_t> &p_data, bool p_use_restart_indices) {
	uint32_t usage = RD_BUFUSAGE_INDEX | RD_BUFUSAGE_COPY_DST;
	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_buffer_create(rid.get_id(), p_size_indices, usage, p_data.ptr(), (size_t)p_data.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: index_buffer_create failed (%d)", err));
		return RID();
	}
	BufferInfo bi;
	bi.size = p_size_indices;
	bi.usage = usage;
	buffers[rid] = bi;
	index_arrays[rid] = (uint32_t)p_format;
	return rid;
}

RID RenderingDeviceWgpu::index_array_create(RID p_index_buffer, uint32_t p_index_offset, uint32_t p_index_count) {
	uint32_t *fmt = index_arrays.getptr(p_index_buffer);
	ERR_FAIL_COND_V_MSG(!fmt, RID(), "index_array_create: invalid index buffer");
	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_index_array_create(rid.get_id(), p_index_buffer.get_id(), (uint64_t)p_index_offset * (*fmt == RD_IDXBUF_FORMAT_UINT32 ? 4u : 2u), p_index_count, *fmt == RD_IDXBUF_FORMAT_UINT32 ? 1u : 0u);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: index_array_create failed (%d)", err));
		return RID();
	}
	index_arrays[rid] = *fmt;
	return rid;
}

/* Shader */

bool RenderingDeviceWgpu::has_feature(const Features p_feature) const {
	switch (p_feature) {
		case SUPPORTS_MULTIVIEW:
			return false;
		case SUPPORTS_FSR_HALF_FLOAT:
			return false;
		case SUPPORTS_ATTACHMENT_VRS:
			return false;
		case SUPPORTS_FRAGMENT_SHADER_WITH_ONLY_SIDE_EFFECTS:
			return true;
		default:
			return false;
	}
}

String RenderingDeviceWgpu::shader_get_binary_cache_key() const {
	return "wgpu-spirv-1";
}

Vector<uint8_t> RenderingDeviceWgpu::shader_compile_binary_from_spirv(const Vector<ShaderStageSPIRVData> &p_spirv, const String &p_shader_name) {
	Vector<uint8_t> ret;
	s_put32(ret, GDX_MAGIC);
	CharString name = p_shader_name.utf8();
	s_put32(ret, (uint32_t)name.length());
	for (int i = 0; i < name.length(); i++) {
		ret.append((uint8_t)name[i]);
	}
	s_put32(ret, (uint32_t)p_spirv.size());
	for (int i = 0; i < p_spirv.size(); i++) {
		s_put32(ret, (uint32_t)p_spirv[i].shader_stage);
		s_put32(ret, (uint32_t)p_spirv[i].spir_v.size());
		ret.append_array(p_spirv[i].spir_v);
	}
	return ret;
}

RID RenderingDeviceWgpu::shader_create_from_bytecode(const Vector<uint8_t> &p_shader_binary) {
	RID rid = RID::from_uint64(next_rid());

	LocalVector<GdxRdStageSpirv> stages;
	LocalVector<Vector<uint8_t>> stage_data;

	size_t pos = 0;
	auto read_u32 = [&](uint32_t &r_val) -> bool {
		if (pos + 4 > (size_t)p_shader_binary.size()) {
			return false;
		}
		memcpy(&r_val, p_shader_binary.ptr() + pos, 4);
		pos += 4;
		return true;
	};

	uint32_t magic = 0;
	if (!read_u32(magic) || magic != GDX_MAGIC) {
		ERR_PRINT("RenderingDeviceWgpu: bad shader binary magic");
		return RID();
	}
	uint32_t name_len = 0;
	if (!read_u32(name_len)) {
		return RID();
	}
	pos += name_len;
	uint32_t stage_count = 0;
	if (!read_u32(stage_count)) {
		return RID();
	}
	for (uint32_t i = 0; i < stage_count; i++) {
		uint32_t stage = 0;
		uint32_t size = 0;
		if (!read_u32(stage) || !read_u32(size)) {
			return RID();
		}
		if (pos + size > (size_t)p_shader_binary.size()) {
			return RID();
		}
		Vector<uint8_t> data;
		data.resize((int)size);
		memcpy(data.ptrw(), p_shader_binary.ptr() + pos, size);
		pos += size;
		stage_data.push_back(data);
		GdxRdStageSpirv s;
		s.stage = stage;
		s.data = stage_data[stage_data.size() - 1].ptr();
		s.size = size;
		stages.push_back(s);
	}
	uint32_t err = gdx_rd_shader_create(rid.get_id(), stages.ptr(), (uint32_t)stages.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: shader_create failed (%d)", err));
		return RID();
	}

	ShaderInfo si;
	uint64_t mask = gdx_rd_shader_vertex_input_mask(rid.get_id());
	si.vertex_input_mask = mask;
	uint32_t gx = 1, gy = 1, gz = 1;
	gdx_rd_shader_workgroup_size(rid.get_id(), &gx, &gy, &gz);
	si.workgroup_size[0] = gx;
	si.workgroup_size[1] = gy;
	si.workgroup_size[2] = gz;
	shaders[rid] = si;
	return rid;
}

uint32_t RenderingDeviceWgpu::shader_get_vertex_input_attribute_mask(RID p_shader) {
	ShaderInfo *si = shaders.getptr(p_shader);
	ERR_FAIL_COND_V_MSG(!si, 0, "shader_get_vertex_input_attribute_mask: invalid shader");
	return (uint32_t)si->vertex_input_mask;
}

/* Buffers and uniform sets */

RID RenderingDeviceWgpu::uniform_buffer_create(uint32_t p_size_bytes, const Vector<uint8_t> &p_data) {
	uint32_t usage = RD_BUFUSAGE_UNIFORM | RD_BUFUSAGE_COPY_DST;
	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_buffer_create(rid.get_id(), p_size_bytes ? p_size_bytes : (uint64_t)p_data.size(), usage, p_data.ptr(), (size_t)p_data.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: uniform_buffer_create failed (%d)", err));
		return RID();
	}
	BufferInfo bi;
	bi.size = p_size_bytes ? p_size_bytes : (uint64_t)p_data.size();
	bi.usage = usage;
	buffers[rid] = bi;
	return rid;
}

RID RenderingDeviceWgpu::storage_buffer_create(uint32_t p_size, const Vector<uint8_t> &p_data, BitField<StorageBufferUsage> p_usage) {
	uint32_t usage = RD_BUFUSAGE_STORAGE | RD_BUFUSAGE_COPY_SRC | RD_BUFUSAGE_COPY_DST;
	if (p_usage & STORAGE_BUFFER_USAGE_DISPATCH_INDIRECT) {
		usage |= RD_BUFUSAGE_INDIRECT;
	}
	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_buffer_create(rid.get_id(), p_size ? p_size : (uint64_t)p_data.size(), usage, p_data.ptr(), (size_t)p_data.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: storage_buffer_create failed (%d)", err));
		return RID();
	}
	BufferInfo bi;
	bi.size = p_size ? p_size : (uint64_t)p_data.size();
	bi.usage = usage;
	buffers[rid] = bi;
	return rid;
}

RID RenderingDeviceWgpu::texture_buffer_create(uint32_t p_size_elements, DataFormat p_format, const Vector<uint8_t> &p_data) {
	// Texel buffers do not exist in wgpu; storage buffer fallback.
	return storage_buffer_create(p_size_elements * 4, p_data);
}

RID RenderingDeviceWgpu::uniform_set_create(const Vector<Uniform> &p_uniforms, RID p_shader, uint32_t p_shader_set) {
	LocalVector<GdxRdUniformEntry> entries;
	for (int i = 0; i < p_uniforms.size(); i++) {
		const Uniform &u = p_uniforms[i];
		uint32_t count = u.get_id_count();
		if (count == 0) {
			continue;
		}
		switch (u.uniform_type) {
			case UNIFORM_TYPE_SAMPLER: {
				for (uint32_t j = 0; j < count; j++) {
					GdxRdUniformEntry e;
					memset(&e, 0, sizeof(e));
					e.uniform_type = GDX_RD_UNIFORM_TYPE_SAMPLER;
					e.binding = u.binding;
					e.id = u.get_id(j).get_id();
					e.array_size = 1;
					entries.push_back(e);
				}
			} break;
			case UNIFORM_TYPE_SAMPLER_WITH_TEXTURE: {
				// Godot interleaves ids as [sampler, texture, ...].
				ERR_FAIL_COND_V_MSG(count % 2 != 0, RID(), "uniform_set_create: SAMPLER_WITH_TEXTURE needs sampler/texture pairs");
				for (uint32_t j = 0; j < count / 2; j++) {
					GdxRdUniformEntry e;
					memset(&e, 0, sizeof(e));
					e.uniform_type = GDX_RD_UNIFORM_TYPE_SAMPLER_WITH_TEXTURE;
					e.binding = u.binding;
					e.id = u.get_id(j * 2 + 1).get_id(); // texture
					e.id_aux = u.get_id(j * 2).get_id(); // sampler
					e.array_size = 1;
					entries.push_back(e);
				}
			} break;
			case UNIFORM_TYPE_TEXTURE: {
				for (uint32_t j = 0; j < count; j++) {
					GdxRdUniformEntry e;
					memset(&e, 0, sizeof(e));
					e.uniform_type = GDX_RD_UNIFORM_TYPE_TEXTURE;
					e.binding = u.binding;
					e.id = u.get_id(j).get_id();
					e.array_size = 1;
					entries.push_back(e);
				}
			} break;
			case UNIFORM_TYPE_IMAGE: {
				for (uint32_t j = 0; j < count; j++) {
					GdxRdUniformEntry e;
					memset(&e, 0, sizeof(e));
					e.uniform_type = GDX_RD_UNIFORM_TYPE_IMAGE;
					e.binding = u.binding;
					e.id = u.get_id(j).get_id();
					e.array_size = 1;
					entries.push_back(e);
				}
			} break;
			case UNIFORM_TYPE_TEXTURE_BUFFER:
			case UNIFORM_TYPE_IMAGE_BUFFER:
			case UNIFORM_TYPE_UNIFORM_BUFFER:
			case UNIFORM_TYPE_STORAGE_BUFFER: {
				GdxRdUniformEntry e;
				memset(&e, 0, sizeof(e));
				e.uniform_type = (uint32_t)u.uniform_type;
				e.binding = u.binding;
				e.id = u.get_id(0).get_id();
				e.array_size = 1;
				entries.push_back(e);
			} break;
			case UNIFORM_TYPE_INPUT_ATTACHMENT: {
				for (uint32_t j = 0; j < count; j++) {
					GdxRdUniformEntry e;
					memset(&e, 0, sizeof(e));
					e.uniform_type = GDX_RD_UNIFORM_TYPE_INPUT_ATTACHMENT;
					e.binding = u.binding;
					e.id = u.get_id(j).get_id();
					e.array_size = 1;
					entries.push_back(e);
				}
			} break;
			case UNIFORM_TYPE_SAMPLER_WITH_TEXTURE_BUFFER:
			default: {
				ERR_PRINT(vformat("RenderingDeviceWgpu: unsupported uniform type %d", (int)u.uniform_type));
				return RID();
			} break;
		}
	}

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_uniform_set_create(rid.get_id(), entries.ptr(), (uint32_t)entries.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: uniform_set_create failed (%d)", err));
		return RID();
	}
	uniform_sets[rid] = p_shader_set;
	return rid;
}

bool RenderingDeviceWgpu::uniform_set_is_valid(RID p_uniform_set) {
	return uniform_sets.has(p_uniform_set);
}

void RenderingDeviceWgpu::uniform_set_set_invalidation_callback(RID p_uniform_set, InvalidationCallback p_callback, void *p_userdata) {
}

Error RenderingDeviceWgpu::buffer_update(RID p_buffer, uint32_t p_offset, uint32_t p_size, const void *p_data, BitField<BarrierMask> p_post_barrier) {
	ERR_FAIL_COND_V_MSG(!buffers.has(p_buffer), ERR_INVALID_PARAMETER, "buffer_update: invalid buffer");
	uint32_t err = gdx_rd_buffer_update(p_buffer.get_id(), (const uint8_t *)p_data, p_size, p_offset);
	return err == 0 ? OK : ERR_INVALID_DATA;
}

Error RenderingDeviceWgpu::buffer_clear(RID p_buffer, uint32_t p_offset, uint32_t p_size, BitField<BarrierMask> p_post_barrier) {
	ERR_FAIL_COND_V_MSG(!buffers.has(p_buffer), ERR_INVALID_PARAMETER, "buffer_clear: invalid buffer");
	uint32_t err = gdx_rd_buffer_clear(p_buffer.get_id(), 0.0f, p_offset, p_size);
	return err == 0 ? OK : ERR_INVALID_DATA;
}

Vector<uint8_t> RenderingDeviceWgpu::buffer_get_data(RID p_buffer, uint32_t p_offset, uint32_t p_size) {
	Vector<uint8_t> ret;
	BufferInfo *bi = buffers.getptr(p_buffer);
	ERR_FAIL_COND_V_MSG(!bi, ret, "buffer_get_data: invalid buffer");
	uint64_t total = bi->size;
	ERR_FAIL_COND_V(p_offset > total, ret);
	uint64_t len = p_size ? p_size : (total - p_offset);
	ret.resize((int)len);
	uint32_t err = gdx_rd_buffer_get_data(p_buffer.get_id(), ret.ptrw(), (size_t)len);
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: buffer_get_data failed (%d)", err));
		return Vector<uint8_t>();
	}
	return ret;
}

/* Render pipeline */

bool RenderingDeviceWgpu::render_pipeline_is_valid(RID p_pipeline) {
	return render_pipelines.has(p_pipeline);
}

RID RenderingDeviceWgpu::render_pipeline_create(RID p_shader, FramebufferFormatID p_framebuffer_format, VertexFormatID p_vertex_format, RenderPrimitive p_render_primitive, const PipelineRasterizationState &p_rasterization_state, const PipelineMultisampleState &p_multisample_state, const PipelineDepthStencilState &p_depth_stencil_state, const PipelineColorBlendState &p_blend_state, BitField<PipelineDynamicStateFlags> p_dynamic_state_flags, uint32_t p_for_render_pass, const Vector<PipelineSpecializationConstant> &p_specialization_constants) {
	ERR_FAIL_COND_V_MSG(!shaders.has(p_shader), RID(), "render_pipeline_create: invalid shader");
	ERR_FAIL_COND_V_MSG(framebuffer_formats.getptr((uint64_t)p_framebuffer_format) == nullptr, RID(), "render_pipeline_create: invalid framebuffer format");

	GdxRdRenderPipelineDesc desc;
	memset(&desc, 0, sizeof(desc));
	desc.shader_id = p_shader.get_id();
	desc.framebuffer_format = (uint64_t)p_framebuffer_format;
	desc.vertex_format = p_vertex_format == INVALID_ID ? 0 : (uint64_t)p_vertex_format;
	desc.render_primitive = (uint32_t)p_render_primitive;

	desc.line_width = p_rasterization_state.line_width;
	desc.polygon_cull_mode = (uint32_t)p_rasterization_state.cull_mode;
	desc.front_face = (uint32_t)p_rasterization_state.front_face;
	desc.depth_bias_mode = p_rasterization_state.depth_bias_enabled ? 1u : 0u;
	desc.depth_bias_constant = p_rasterization_state.depth_bias_constant_factor;
	desc.depth_bias_slope = p_rasterization_state.depth_bias_slope_factor;
	desc.depth_bias_clamp = p_rasterization_state.depth_bias_clamp;

	desc.sample_count = (uint32_t)p_multisample_state.sample_count;
	uint32_t sample_mask = 0;
	for (int i = 0; i < p_multisample_state.sample_mask.size(); i++) {
		sample_mask |= p_multisample_state.sample_mask[i];
	}
	desc.sample_mask = sample_mask;
	desc.enable_alpha_to_coverage = p_multisample_state.enable_alpha_to_coverage ? 1u : 0u;

	desc.enable_depth_test = p_depth_stencil_state.enable_depth_test ? 1u : 0u;
	desc.enable_depth_write = p_depth_stencil_state.enable_depth_write ? 1u : 0u;
	desc.depth_compare_operator = (uint32_t)p_depth_stencil_state.depth_compare_operator;
	desc.enable_depth_range = p_depth_stencil_state.enable_depth_range ? 1u : 0u;
	desc.depth_range_min = p_depth_stencil_state.depth_range_min;
	desc.depth_range_max = p_depth_stencil_state.depth_range_max;
	desc.enable_stencil = p_depth_stencil_state.enable_stencil ? 1u : 0u;

	desc.stencil_front[0] = (uint32_t)p_depth_stencil_state.front_op.fail;
	desc.stencil_front[1] = (uint32_t)p_depth_stencil_state.front_op.pass;
	desc.stencil_front[2] = (uint32_t)p_depth_stencil_state.front_op.depth_fail;
	desc.stencil_front[3] = (uint32_t)p_depth_stencil_state.front_op.compare;
	desc.stencil_back[0] = (uint32_t)p_depth_stencil_state.back_op.fail;
	desc.stencil_back[1] = (uint32_t)p_depth_stencil_state.back_op.pass;
	desc.stencil_back[2] = (uint32_t)p_depth_stencil_state.back_op.depth_fail;
	desc.stencil_back[3] = (uint32_t)p_depth_stencil_state.back_op.compare;
	// wgpu has one stencil reference and no per-face masks; use the front face.
	desc.stencil_reference = p_depth_stencil_state.front_op.reference;
	desc.stencil_write_mask = p_depth_stencil_state.front_op.write_mask;
	desc.stencil_compare_mask = p_depth_stencil_state.front_op.compare_mask;

	desc.enable_logic_op = p_blend_state.enable_logic_op ? 1u : 0u;
	desc.logic_op = (uint32_t)p_blend_state.logic_op;
	desc.blend_color[0] = p_blend_state.blend_constant.r;
	desc.blend_color[1] = p_blend_state.blend_constant.g;
	desc.blend_color[2] = p_blend_state.blend_constant.b;
	desc.blend_color[3] = p_blend_state.blend_constant.a;
	desc.attachment_count = (uint32_t)p_blend_state.attachments.size();
	desc.attachments_offset = 0;
	desc.dynamic_state_flags = (uint32_t)p_dynamic_state_flags;

	LocalVector<GdxRdColorBlendAttachment> atts;
	for (int i = 0; i < p_blend_state.attachments.size(); i++) {
		const PipelineColorBlendState::Attachment &a = p_blend_state.attachments[i];
		GdxRdColorBlendAttachment ca;
		ca.enable_blend = a.enable_blend ? 1u : 0u;
		ca.color_blend_op = (uint32_t)a.color_blend_op;
		ca.src_color_blend_factor = (uint32_t)a.src_color_blend_factor;
		ca.dst_color_blend_factor = (uint32_t)a.dst_color_blend_factor;
		ca.alpha_blend_op = (uint32_t)a.alpha_blend_op;
		ca.src_alpha_blend_factor = (uint32_t)a.src_alpha_blend_factor;
		ca.dst_alpha_blend_factor = (uint32_t)a.dst_alpha_blend_factor;
		ca.write_r = a.write_r ? 1u : 0u;
		ca.write_g = a.write_g ? 1u : 0u;
		ca.write_b = a.write_b ? 1u : 0u;
		ca.write_a = a.write_a ? 1u : 0u;
		atts.push_back(ca);
	}

	LocalVector<GdxRdSpecConstant> specs;
	for (int i = 0; i < p_specialization_constants.size(); i++) {
		const PipelineSpecializationConstant &sc = p_specialization_constants[i];
		GdxRdSpecConstant s;
		s.value_u32 = sc.int_value;
		s.type_bits = (uint32_t)sc.type;
		s.constant_id = sc.constant_id;
		s.is_bool = sc.type == PIPELINE_SPECIALIZATION_CONSTANT_TYPE_BOOL ? 1u : 0u;
		s.is_float = sc.type == PIPELINE_SPECIALIZATION_CONSTANT_TYPE_FLOAT ? 1u : 0u;
		specs.push_back(s);
	}

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_render_pipeline_create(rid.get_id(), &desc, atts.ptr(), specs.ptr(), (uint32_t)specs.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: render_pipeline_create failed (%d)", err));
		return RID();
	}
	render_pipelines[rid] = p_shader;
	return rid;
}

/* Compute pipeline */

RID RenderingDeviceWgpu::compute_pipeline_create(RID p_shader, const Vector<PipelineSpecializationConstant> &p_specialization_constants) {
	ERR_FAIL_COND_V_MSG(!shaders.has(p_shader), RID(), "compute_pipeline_create: invalid shader");

	LocalVector<GdxRdSpecConstant> specs;
	for (int i = 0; i < p_specialization_constants.size(); i++) {
		const PipelineSpecializationConstant &sc = p_specialization_constants[i];
		GdxRdSpecConstant s;
		s.value_u32 = sc.int_value;
		s.type_bits = (uint32_t)sc.type;
		s.constant_id = sc.constant_id;
		s.is_bool = sc.type == PIPELINE_SPECIALIZATION_CONSTANT_TYPE_BOOL ? 1u : 0u;
		s.is_float = sc.type == PIPELINE_SPECIALIZATION_CONSTANT_TYPE_FLOAT ? 1u : 0u;
		specs.push_back(s);
	}

	RID rid = RID::from_uint64(next_rid());
	uint32_t err = gdx_rd_compute_pipeline_create(rid.get_id(), p_shader.get_id(), specs.ptr(), (uint32_t)specs.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: compute_pipeline_create failed (%d)", err));
		return RID();
	}
	compute_pipelines[rid] = p_shader;
	return rid;
}

bool RenderingDeviceWgpu::compute_pipeline_is_valid(RID p_pipeline) {
	return compute_pipelines.has(p_pipeline);
}

/* Screen */

int RenderingDeviceWgpu::screen_get_width(DisplayServer::WindowID p_screen) const {
	uint32_t w = 0, h = 0;
	gdx_rd_screen_size(&w, &h);
	return (int)w;
}

int RenderingDeviceWgpu::screen_get_height(DisplayServer::WindowID p_screen) const {
	uint32_t w = 0, h = 0;
	gdx_rd_screen_size(&w, &h);
	return (int)h;
}

FramebufferFormatID RenderingDeviceWgpu::screen_get_framebuffer_format() const {
	return screen_framebuffer_format;
}

/* Draw list */

DrawListID RenderingDeviceWgpu::draw_list_begin_for_screen(DisplayServer::WindowID p_screen, const Color &p_clear_color) {
	ERR_FAIL_COND_V_MSG(current_draw_list.open, INVALID_ID, "Only one draw list can be active at the same time.");

	GdxRdDrawListParams params;
	stream_begin(params, RID(), screen_framebuffer_format);
	current_draw_list.params.fb_id = 0;
	current_draw_list.params.color_action = GDX_RD_INITIAL_ACTION_CLEAR;
	current_draw_list.params.color_final = GDX_RD_FINAL_ACTION_READ;
	current_draw_list.params.depth_initial = GDX_RD_INITIAL_ACTION_KEEP;
	current_draw_list.params.depth_final = GDX_RD_FINAL_ACTION_DISCARD;
	current_draw_list.params.clear_colors[0][0] = p_clear_color.r;
	current_draw_list.params.clear_colors[0][1] = p_clear_color.g;
	current_draw_list.params.clear_colors[0][2] = p_clear_color.b;
	current_draw_list.params.clear_colors[0][3] = p_clear_color.a;
	return 1;
}

DrawListID RenderingDeviceWgpu::draw_list_begin(RID p_framebuffer, InitialAction p_initial_color_action, FinalAction p_final_color_action, InitialAction p_initial_depth_action, FinalAction p_final_depth_action, const Vector<Color> &p_clear_color_values, float p_clear_depth, uint32_t p_clear_stencil, const Rect2 &p_region, const Vector<RID> &p_storage_textures) {
	ERR_FAIL_COND_V_MSG(current_draw_list.open, INVALID_ID, "Only one draw list can be active at the same time.");
	ERR_FAIL_COND_V_MSG(!framebuffers.has(p_framebuffer), INVALID_ID, "draw_list_begin: invalid framebuffer");
	if (!p_region.position.is_zero_approx() || !p_region.size.is_zero_approx()) {
		// Sub-region passes are folded into full-framebuffer passes; the
		// stock Forward+/Mobile renderers only use regions for screen passes.
		WARN_PRINT_ONCE("RenderingDeviceWgpu: draw list region ignored");
	}

	FramebufferInfo *fb = framebuffers.getptr(p_framebuffer);
	GdxRdDrawListParams params;
	stream_begin(params, p_framebuffer, fb->format);
	current_draw_list.params.fb_id = p_framebuffer.get_id();
	current_draw_list.params.color_action = (uint32_t)p_initial_color_action;
	current_draw_list.params.color_final = (uint32_t)p_final_color_action;
	current_draw_list.params.depth_initial = (uint32_t)p_initial_depth_action;
	current_draw_list.params.depth_final = (uint32_t)p_final_depth_action;
	current_draw_list.params.clear_depth = p_clear_depth;
	current_draw_list.params.clear_stencil = p_clear_stencil;
	for (int i = 0; i < MIN(p_clear_color_values.size(), 8); i++) {
		current_draw_list.params.clear_colors[i][0] = p_clear_color_values[i].r;
		current_draw_list.params.clear_colors[i][1] = p_clear_color_values[i].g;
		current_draw_list.params.clear_colors[i][2] = p_clear_color_values[i].b;
		current_draw_list.params.clear_colors[i][3] = p_clear_color_values[i].a;
	}
	return 1;
}

Error RenderingDeviceWgpu::draw_list_begin_split(RID p_framebuffer, uint32_t p_splits, DrawListID *r_split_ids, InitialAction p_initial_color_action, FinalAction p_final_color_action, InitialAction p_initial_depth_action, FinalAction p_final_depth_action, const Vector<Color> &p_clear_color_values, float p_clear_depth, uint32_t p_clear_stencil, const Rect2 &p_region, const Vector<RID> &p_storage_textures) {
	ERR_FAIL_COND_V_MSG(p_splits > 1, ERR_UNAVAILABLE, "RenderingDeviceWgpu: split draw lists are not supported");
	DrawListID id = draw_list_begin(p_framebuffer, p_initial_color_action, p_final_color_action, p_initial_depth_action, p_final_depth_action, p_clear_color_values, p_clear_depth, p_clear_stencil, p_region, p_storage_textures);
	if (id == INVALID_ID) {
		return ERR_CANT_CREATE;
	}
	if (r_split_ids) {
		r_split_ids[0] = id;
	}
	return OK;
}

void RenderingDeviceWgpu::draw_list_set_blend_constants(DrawListID p_list, const Color &p_color) {
	if (!current_draw_list.open) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 4, 16);
	s_putf32(s, p_color.r);
	s_putf32(s, p_color.g);
	s_putf32(s, p_color.b);
	s_putf32(s, p_color.a);
}

void RenderingDeviceWgpu::draw_list_bind_render_pipeline(DrawListID p_list, RID p_render_pipeline) {
	if (!current_draw_list.open || !render_pipelines.has(p_render_pipeline)) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 0, 8);
	s_put64(s, p_render_pipeline.get_id());
}

void RenderingDeviceWgpu::draw_list_bind_uniform_set(DrawListID p_list, RID p_uniform_set, uint32_t p_index) {
	if (!current_draw_list.open || !uniform_sets.has(p_uniform_set)) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 1, 12);
	s_put32(s, p_index);
	s_put64(s, p_uniform_set.get_id());
}

void RenderingDeviceWgpu::draw_list_bind_vertex_array(DrawListID p_list, RID p_vertex_array) {
	if (!current_draw_list.open || !vertex_arrays.has(p_vertex_array)) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 2, 8);
	s_put64(s, p_vertex_array.get_id());
}

void RenderingDeviceWgpu::draw_list_bind_index_array(DrawListID p_list, RID p_index_array) {
	if (!current_draw_list.open || !index_arrays.has(p_index_array)) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 3, 8);
	s_put64(s, p_index_array.get_id());
}

void RenderingDeviceWgpu::draw_list_set_line_width(DrawListID p_list, float p_width) {
	if (!current_draw_list.open) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 5, 4);
	s_putf32(s, p_width);
}

void RenderingDeviceWgpu::draw_list_set_push_constant(DrawListID p_list, const void *p_data, uint32_t p_data_size) {
	if (!current_draw_list.open || p_data_size == 0 || p_data == nullptr) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 6, (uint16_t)p_data_size);
	const uint8_t *b = (const uint8_t *)p_data;
	for (uint32_t i = 0; i < p_data_size; i++) {
		s.append(b[i]);
	}
}

void RenderingDeviceWgpu::draw_list_draw(DrawListID p_list, bool p_use_indices, uint32_t p_instances, uint32_t p_procedural_vertices) {
	if (!current_draw_list.open) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 7, 12);
	s_put32(s, p_use_indices ? 1u : 0u);
	s_put32(s, p_instances);
	s_put32(s, p_procedural_vertices);
}

void RenderingDeviceWgpu::draw_list_enable_scissor(DrawListID p_list, const Rect2 &p_rect) {
	if (!current_draw_list.open) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 8, 16);
	s_put32(s, (uint32_t)(int32_t)p_rect.position.x);
	s_put32(s, (uint32_t)(int32_t)p_rect.position.y);
	s_put32(s, (uint32_t)(int32_t)p_rect.size.x);
	s_put32(s, (uint32_t)(int32_t)p_rect.size.y);
}

void RenderingDeviceWgpu::draw_list_disable_scissor(DrawListID p_list) {
	if (!current_draw_list.open) {
		return;
	}
	Vector<uint8_t> &s = current_draw_list.stream;
	s_cmd16(s, 9, 0);
}

uint32_t RenderingDeviceWgpu::draw_list_get_current_pass() {
	return 0;
}

DrawListID RenderingDeviceWgpu::draw_list_switch_to_next_pass() {
	if (!current_draw_list.open) {
		return INVALID_ID;
	}
	// Every executed stream is its own render pass on the shared encoder;
	// finish the current one and open a fresh stream with the same params.
	Error err = finish_draw_list(current_draw_list.params, current_draw_list.stream);
	ERR_FAIL_COND_V(err != OK, INVALID_ID);
	current_draw_list.stream.clear();
	return 1;
}

Error RenderingDeviceWgpu::draw_list_switch_to_next_pass_split(uint32_t p_splits, DrawListID *r_split_ids) {
	ERR_FAIL_COND_V_MSG(p_splits > 1, ERR_UNAVAILABLE, "RenderingDeviceWgpu: split draw lists are not supported");
	DrawListID id = draw_list_switch_to_next_pass();
	if (id == INVALID_ID) {
		return ERR_CANT_CREATE;
	}
	if (r_split_ids) {
		r_split_ids[0] = id;
	}
	return OK;
}

void RenderingDeviceWgpu::draw_list_end(BitField<BarrierMask> p_post_barrier) {
	if (!current_draw_list.open) {
		return;
	}
	finish_draw_list(current_draw_list.params, current_draw_list.stream);
	current_draw_list.open = false;
	current_draw_list.stream.clear();
}

/* Compute list */

ComputeListID RenderingDeviceWgpu::compute_list_begin(bool p_allow_draw_overlap) {
	ERR_FAIL_COND_V_MSG(current_draw_list.open, INVALID_ID, "Only one draw/compute list can be active at the same time.");
	current_compute_list = ComputeList();
	return 1;
}

void RenderingDeviceWgpu::compute_list_bind_compute_pipeline(ComputeListID p_list, RID p_compute_pipeline) {
	if (!compute_pipelines.has(p_compute_pipeline)) {
		return;
	}
	Vector<uint8_t> &s = current_compute_list.stream;
	s_cmd16(s, 16, 8);
	s_put64(s, p_compute_pipeline.get_id());
}

void RenderingDeviceWgpu::compute_list_bind_uniform_set(ComputeListID p_list, RID p_uniform_set, uint32_t p_index) {
	if (!uniform_sets.has(p_uniform_set)) {
		return;
	}
	Vector<uint8_t> &s = current_compute_list.stream;
	s_cmd16(s, 1, 12);
	s_put32(s, p_index);
	s_put64(s, p_uniform_set.get_id());
}

void RenderingDeviceWgpu::compute_list_set_push_constant(ComputeListID p_list, const void *p_data, uint32_t p_data_size) {
	if (p_data_size == 0 || p_data == nullptr) {
		return;
	}
	Vector<uint8_t> &s = current_compute_list.stream;
	s_cmd16(s, 6, (uint16_t)p_data_size);
	const uint8_t *b = (const uint8_t *)p_data;
	for (uint32_t i = 0; i < p_data_size; i++) {
		s.append(b[i]);
	}
}

void RenderingDeviceWgpu::compute_list_dispatch(ComputeListID p_list, uint32_t p_x_groups, uint32_t p_y_groups, uint32_t p_z_groups) {
	Vector<uint8_t> &s = current_compute_list.stream;
	s_cmd16(s, 17, 12);
	s_put32(s, p_x_groups);
	s_put32(s, p_y_groups);
	s_put32(s, p_z_groups);
}

void RenderingDeviceWgpu::compute_list_dispatch_threads(ComputeListID p_list, uint32_t p_x_threads, uint32_t p_y_threads, uint32_t p_z_threads) {
	// Resolve the workgroup size of the last bound compute pipeline.
	RID last_pipeline;
	for (size_t i = 0; i + 12 <= current_compute_list.stream.size(); i++) {
		if (current_compute_list.stream[i] == 16 && current_compute_list.stream[i + 1] == 0 && current_compute_list.stream[i + 2] == 8 && current_compute_list.stream[i + 3] == 0) {
			uint64_t id = 0;
			memcpy(&id, current_compute_list.stream.ptr() + i + 4, 8);
			last_pipeline = RID::from_uint64(id);
		}
	}
	uint32_t gx = 1, gy = 1, gz = 1;
	if (last_pipeline.is_valid()) {
		RID shader = compute_pipelines.getptr(last_pipeline) ? *compute_pipelines.getptr(last_pipeline) : RID();
		if (shader.is_valid()) {
			gdx_rd_shader_workgroup_size(shader.get_id(), &gx, &gy, &gz);
		}
	}
	gx = MAX(1u, gx);
	gy = MAX(1u, gy);
	gz = MAX(1u, gz);
	compute_list_dispatch(p_list, (p_x_threads + gx - 1) / gx, (p_y_threads + gy - 1) / gy, (p_z_threads + gz - 1) / gz);
}

void RenderingDeviceWgpu::compute_list_dispatch_indirect(ComputeListID p_list, RID p_buffer, uint32_t p_offset) {
	Vector<uint8_t> &s = current_compute_list.stream;
	s_cmd16(s, 18, 16);
	s_put64(s, p_buffer.get_id());
	s_put64(s, p_offset);
}

void RenderingDeviceWgpu::compute_list_add_barrier(ComputeListID p_list) {
	Vector<uint8_t> &s = current_compute_list.stream;
	s_cmd16(s, 19, 0);
}

void RenderingDeviceWgpu::compute_list_end(BitField<BarrierMask> p_post_barrier) {
	if (current_compute_list.stream.is_empty()) {
		return;
	}
	uint32_t err = gdx_rd_compute_list_execute(current_compute_list.stream.ptr(), current_compute_list.stream.size());
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: compute list execute failed (%d)", err));
	}
	current_compute_list.stream.clear();
}

/* Other */

void RenderingDeviceWgpu::barrier(BitField<BarrierMask> p_from, BitField<BarrierMask> p_to) {
	gdx_rd_barrier();
}

void RenderingDeviceWgpu::full_barrier() {
	gdx_rd_barrier();
}

void RenderingDeviceWgpu::free(RID p_id) {
	if (textures.has(p_id)) {
		textures.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_TEXTURE, p_id.get_id());
		return;
	}
	if (buffers.has(p_id)) {
		buffers.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_BUFFER, p_id.get_id());
		return;
	}
	if (vertex_formats.has(p_id)) {
		vertex_formats.erase(p_id);
		return;
	}
	if (vertex_arrays.has(p_id)) {
		vertex_arrays.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_VERTEX_ARRAY, p_id.get_id());
		return;
	}
	if (index_arrays.has(p_id)) {
		index_arrays.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_INDEX_ARRAY, p_id.get_id());
		return;
	}
	if (framebuffers.has(p_id)) {
		framebuffers.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_FRAMEBUFFER, p_id.get_id());
		return;
	}
	if (shaders.has(p_id)) {
		shaders.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_SHADER, p_id.get_id());
		return;
	}
	if (uniform_sets.has(p_id)) {
		uniform_sets.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_UNIFORM_SET, p_id.get_id());
		return;
	}
	if (render_pipelines.has(p_id)) {
		render_pipelines.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_RENDER_PIPELINE, p_id.get_id());
		return;
	}
	if (compute_pipelines.has(p_id)) {
		compute_pipelines.erase(p_id);
		gdx_rd_free(GDX_RD_RESOURCE_COMPUTE_PIPELINE, p_id.get_id());
		return;
	}
	// Samplers have no C++ registry entry; free by kind.
	gdx_rd_free(GDX_RD_RESOURCE_SAMPLER, p_id.get_id());
}

void RenderingDeviceWgpu::capture_timestamp(const String &p_name) {
	capture_names.push_back(p_name);
	capture_cpu_times.push_back(OS::get_singleton()->get_ticks_usec());
}

uint32_t RenderingDeviceWgpu::get_captured_timestamps_count() const {
	return (uint32_t)capture_names.size();
}

uint64_t RenderingDeviceWgpu::get_captured_timestamps_frame() const {
	return capture_frame;
}

uint64_t RenderingDeviceWgpu::get_captured_timestamp_gpu_time(uint32_t p_index) const {
	// No GPU timestamps through wgpu; report the CPU time.
	return get_captured_timestamp_cpu_time(p_index);
}

uint64_t RenderingDeviceWgpu::get_captured_timestamp_cpu_time(uint32_t p_index) const {
	return p_index < capture_cpu_times.size() ? capture_cpu_times[p_index] : 0;
}

String RenderingDeviceWgpu::get_captured_timestamp_name(uint32_t p_index) const {
	return p_index < capture_names.size() ? capture_names[p_index] : String();
}

/* Limits and workarounds */

uint64_t RenderingDeviceWgpu::limit_get(Limit p_limit) const {
	return gdx_rd_get_limit((uint32_t)p_limit);
}

void RenderingDeviceWgpu::prepare_screen_for_drawing() {
	uint32_t err = gdx_rd_begin_frame();
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: begin_frame failed (%d)", err));
	}
}

void RenderingDeviceWgpu::swap_buffers() {
	uint32_t err = gdx_rd_end_frame();
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: end_frame failed (%d)", err));
	}
	err = gdx_rd_swap_buffers();
	if (err != 0) {
		ERR_PRINT(vformat("RenderingDeviceWgpu: swap_buffers failed (%d)", err));
	}
	capture_names.clear();
	capture_cpu_times.clear();
	capture_frame++;
}

uint32_t RenderingDeviceWgpu::get_frame_delay() const {
	return 0;
}

void RenderingDeviceWgpu::submit() {
	gdx_rd_sync();
}

void RenderingDeviceWgpu::sync() {
	gdx_rd_sync();
}

uint64_t RenderingDeviceWgpu::get_memory_usage(MemoryType p_type) const {
	return gdx_rd_get_memory_type((uint32_t)p_type);
}

RenderingDevice *RenderingDeviceWgpu::create_local_device() {
	// Local (per-viewport) devices are not supported.
	return nullptr;
}

void RenderingDeviceWgpu::set_resource_name(RID p_id, const String p_name) {
	CharString name = p_name.utf8();
	if (textures.has(p_id)) {
		gdx_rd_set_resource_name(GDX_RD_RESOURCE_TEXTURE, p_id.get_id(), (const uint8_t *)name.get_data(), name.length());
	} else if (buffers.has(p_id)) {
		gdx_rd_set_resource_name(GDX_RD_RESOURCE_BUFFER, p_id.get_id(), (const uint8_t *)name.get_data(), name.length());
	}
}

void RenderingDeviceWgpu::draw_command_begin_label(String p_label_name, const Color p_color) {
}

void RenderingDeviceWgpu::draw_command_insert_label(String p_label_name, const Color p_color) {
}

void RenderingDeviceWgpu::draw_command_end_label() {
}

String RenderingDeviceWgpu::get_device_vendor_name() const {
	return get_device_name();
}

String RenderingDeviceWgpu::get_device_name() const {
	uint8_t buf[256];
	memset(buf, 0, sizeof(buf));
	gdx_rd_get_device_name(buf, sizeof(buf) - 1);
	buf[sizeof(buf) - 1] = 0;
	return String::utf8((const char *)buf);
}

RenderingDevice::DeviceType RenderingDeviceWgpu::get_device_type() const {
	return (RenderingDevice::DeviceType)gdx_rd_get_device_type();
}

String RenderingDeviceWgpu::get_device_api_version() const {
	return "wgpu 30.0";
}

String RenderingDeviceWgpu::get_device_pipeline_cache_uuid() const {
	uint8_t bytes[16];
	memset(bytes, 0, sizeof(bytes));
	gdx_rd_get_pipeline_cache_uuid(bytes);
	static const char *hex = "0123456789abcdef";
	String out;
	for (int i = 0; i < 16; i++) {
		if (i == 4 || i == 6 || i == 8 || i == 12) {
			out += "-";
		}
		out += hex[(bytes[i] >> 4) & 0xF];
		out += hex[bytes[i] & 0xF];
	}
	return out;
}

uint64_t RenderingDeviceWgpu::get_driver_resource(DriverResource p_resource, RID p_rid, uint64_t p_index) {
	return 0;
}
