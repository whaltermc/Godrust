//! Godot `DataFormat` (u32, exact 4.1.4 enum order) to `wgpu::TextureFormat`
//! mapping, generated from `servers/rendering/rendering_device.h`. Formats
//! wgpu cannot express map to `None` and are rejected at creation time.

/// Returns the wgpu texture format for a Godot DataFormat index.
pub fn data_format_to_wgpu(df: u32) -> Option<wgpu::TextureFormat> {
    match df {
        1 => None, // B4G4R4A4 not in wgpu 30 // DATA_FORMAT_R4G4B4A4_UNORM_PACK16
        8 => Some(wgpu::TextureFormat::R8Unorm), // DATA_FORMAT_R8_UNORM
        9 => Some(wgpu::TextureFormat::R8Snorm), // DATA_FORMAT_R8_SNORM
        12 => Some(wgpu::TextureFormat::R8Uint), // DATA_FORMAT_R8_UINT
        13 => Some(wgpu::TextureFormat::R8Sint), // DATA_FORMAT_R8_SINT
        14 => None, // DATA_FORMAT_R8_SRGB
        15 => Some(wgpu::TextureFormat::Rg8Unorm), // DATA_FORMAT_R8G8_UNORM
        16 => Some(wgpu::TextureFormat::Rg8Snorm), // DATA_FORMAT_R8G8_SNORM
        19 => Some(wgpu::TextureFormat::Rg8Uint), // DATA_FORMAT_R8G8_UINT
        20 => Some(wgpu::TextureFormat::Rg8Sint), // DATA_FORMAT_R8G8_SINT
        21 => None, // DATA_FORMAT_R8G8_SRGB
        36 => Some(wgpu::TextureFormat::Rgba8Unorm), // DATA_FORMAT_R8G8B8A8_UNORM
        37 => Some(wgpu::TextureFormat::Rgba8Snorm), // DATA_FORMAT_R8G8B8A8_SNORM
        40 => Some(wgpu::TextureFormat::Rgba8Uint), // DATA_FORMAT_R8G8B8A8_UINT
        41 => Some(wgpu::TextureFormat::Rgba8Sint), // DATA_FORMAT_R8G8B8A8_SINT
        42 => Some(wgpu::TextureFormat::Rgba8UnormSrgb), // DATA_FORMAT_R8G8B8A8_SRGB
        43 => Some(wgpu::TextureFormat::Bgra8Unorm), // DATA_FORMAT_B8G8R8A8_UNORM
        49 => Some(wgpu::TextureFormat::Bgra8UnormSrgb), // DATA_FORMAT_B8G8R8A8_SRGB
        50 => Some(wgpu::TextureFormat::Rgba8Unorm), // DATA_FORMAT_A8B8G8R8_UNORM_PACK32
        51 => Some(wgpu::TextureFormat::Rgba8Snorm), // DATA_FORMAT_A8B8G8R8_SNORM_PACK32
        54 => Some(wgpu::TextureFormat::Rgba8Uint), // DATA_FORMAT_A8B8G8R8_UINT_PACK32
        55 => Some(wgpu::TextureFormat::Rgba8Sint), // DATA_FORMAT_A8B8G8R8_SINT_PACK32
        56 => Some(wgpu::TextureFormat::Rgba8UnormSrgb), // DATA_FORMAT_A8B8G8R8_SRGB_PACK32
        63 => Some(wgpu::TextureFormat::Rgb10a2Unorm), // DATA_FORMAT_A2B10G10R10_UNORM_PACK32
        69 => Some(wgpu::TextureFormat::R16Unorm), // DATA_FORMAT_R16_UNORM
        70 => Some(wgpu::TextureFormat::R16Snorm), // DATA_FORMAT_R16_SNORM
        73 => Some(wgpu::TextureFormat::R16Uint), // DATA_FORMAT_R16_UINT
        74 => Some(wgpu::TextureFormat::R16Sint), // DATA_FORMAT_R16_SINT
        75 => Some(wgpu::TextureFormat::R16Float), // DATA_FORMAT_R16_SFLOAT
        76 => Some(wgpu::TextureFormat::Rg16Unorm), // DATA_FORMAT_R16G16_UNORM
        77 => Some(wgpu::TextureFormat::Rg16Snorm), // DATA_FORMAT_R16G16_SNORM
        80 => Some(wgpu::TextureFormat::Rg16Uint), // DATA_FORMAT_R16G16_UINT
        81 => Some(wgpu::TextureFormat::Rg16Sint), // DATA_FORMAT_R16G16_SINT
        82 => Some(wgpu::TextureFormat::Rg16Float), // DATA_FORMAT_R16G16_SFLOAT
        90 => Some(wgpu::TextureFormat::Rgba16Unorm), // DATA_FORMAT_R16G16B16A16_UNORM
        91 => Some(wgpu::TextureFormat::Rgba16Snorm), // DATA_FORMAT_R16G16B16A16_SNORM
        94 => Some(wgpu::TextureFormat::Rgba16Uint), // DATA_FORMAT_R16G16B16A16_UINT
        95 => Some(wgpu::TextureFormat::Rgba16Sint), // DATA_FORMAT_R16G16B16A16_SINT
        96 => Some(wgpu::TextureFormat::Rgba16Float), // DATA_FORMAT_R16G16B16A16_SFLOAT
        97 => Some(wgpu::TextureFormat::R32Uint), // DATA_FORMAT_R32_UINT
        98 => Some(wgpu::TextureFormat::R32Sint), // DATA_FORMAT_R32_SINT
        99 => Some(wgpu::TextureFormat::R32Float), // DATA_FORMAT_R32_SFLOAT
        100 => Some(wgpu::TextureFormat::Rg32Uint), // DATA_FORMAT_R32G32_UINT
        101 => Some(wgpu::TextureFormat::Rg32Sint), // DATA_FORMAT_R32G32_SINT
        102 => Some(wgpu::TextureFormat::Rg32Float), // DATA_FORMAT_R32G32_SFLOAT
        106 => Some(wgpu::TextureFormat::Rgba32Uint), // DATA_FORMAT_R32G32B32A32_UINT
        107 => Some(wgpu::TextureFormat::Rgba32Sint), // DATA_FORMAT_R32G32B32A32_SINT
        108 => Some(wgpu::TextureFormat::Rgba32Float), // DATA_FORMAT_R32G32B32A32_SFLOAT
        123 => Some(wgpu::TextureFormat::Depth16Unorm), // DATA_FORMAT_D16_UNORM
        124 => Some(wgpu::TextureFormat::Depth24Plus), // DATA_FORMAT_X8_D24_UNORM_PACK32
        125 => Some(wgpu::TextureFormat::Depth32Float), // DATA_FORMAT_D32_SFLOAT
        126 => Some(wgpu::TextureFormat::Stencil8), // DATA_FORMAT_S8_UINT
        128 => Some(wgpu::TextureFormat::Depth24PlusStencil8), // DATA_FORMAT_D24_UNORM_S8_UINT
        129 => Some(wgpu::TextureFormat::Depth32FloatStencil8), // DATA_FORMAT_D32_SFLOAT_S8_UINT
        130 => Some(wgpu::TextureFormat::Bc1RgbaUnorm), // DATA_FORMAT_BC1_RGB_UNORM_BLOCK
        131 => Some(wgpu::TextureFormat::Bc1RgbaUnormSrgb), // DATA_FORMAT_BC1_RGB_SRGB_BLOCK
        132 => Some(wgpu::TextureFormat::Bc1RgbaUnorm), // DATA_FORMAT_BC1_RGBA_UNORM_BLOCK
        133 => Some(wgpu::TextureFormat::Bc1RgbaUnormSrgb), // DATA_FORMAT_BC1_RGBA_SRGB_BLOCK
        134 => Some(wgpu::TextureFormat::Bc2RgbaUnorm), // DATA_FORMAT_BC2_UNORM_BLOCK
        135 => Some(wgpu::TextureFormat::Bc2RgbaUnormSrgb), // DATA_FORMAT_BC2_SRGB_BLOCK
        136 => Some(wgpu::TextureFormat::Bc3RgbaUnorm), // DATA_FORMAT_BC3_UNORM_BLOCK
        137 => Some(wgpu::TextureFormat::Bc3RgbaUnormSrgb), // DATA_FORMAT_BC3_SRGB_BLOCK
        138 => Some(wgpu::TextureFormat::Bc4RUnorm), // DATA_FORMAT_BC4_UNORM_BLOCK
        139 => Some(wgpu::TextureFormat::Bc4RSnorm), // DATA_FORMAT_BC4_SNORM_BLOCK
        140 => Some(wgpu::TextureFormat::Bc5RgUnorm), // DATA_FORMAT_BC5_UNORM_BLOCK
        141 => Some(wgpu::TextureFormat::Bc5RgSnorm), // DATA_FORMAT_BC5_SNORM_BLOCK
        142 => Some(wgpu::TextureFormat::Bc6hRgbUfloat), // DATA_FORMAT_BC6H_UFLOAT_BLOCK
        143 => Some(wgpu::TextureFormat::Bc6hRgbFloat), // DATA_FORMAT_BC6H_SFLOAT_BLOCK
        144 => Some(wgpu::TextureFormat::Bc7RgbaUnorm), // DATA_FORMAT_BC7_UNORM_BLOCK
        145 => Some(wgpu::TextureFormat::Bc7RgbaUnormSrgb), // DATA_FORMAT_BC7_SRGB_BLOCK
        146 => Some(wgpu::TextureFormat::Etc2Rgb8Unorm), // DATA_FORMAT_ETC2_R8G8B8_UNORM_BLOCK
        147 => Some(wgpu::TextureFormat::Etc2Rgb8UnormSrgb), // DATA_FORMAT_ETC2_R8G8B8_SRGB_BLOCK
        148 => Some(wgpu::TextureFormat::Etc2Rgb8A1Unorm), // DATA_FORMAT_ETC2_R8G8B8A1_UNORM_BLOCK
        149 => Some(wgpu::TextureFormat::Etc2Rgb8A1UnormSrgb), // DATA_FORMAT_ETC2_R8G8B8A1_SRGB_BLOCK
        150 => Some(wgpu::TextureFormat::Etc2Rgba8Unorm), // DATA_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK
        151 => Some(wgpu::TextureFormat::Etc2Rgba8UnormSrgb), // DATA_FORMAT_ETC2_R8G8B8A8_SRGB_BLOCK
        152 => Some(wgpu::TextureFormat::EacR11Unorm),        // DATA_FORMAT_EAC_R11_UNORM_BLOCK
        153 => Some(wgpu::TextureFormat::EacR11Snorm),        // DATA_FORMAT_EAC_R11_SNORM_BLOCK
        154 => Some(wgpu::TextureFormat::EacRg11Unorm),       // DATA_FORMAT_EAC_R11G11_UNORM_BLOCK
        155 => Some(wgpu::TextureFormat::EacRg11Snorm),       // DATA_FORMAT_EAC_R11G11_SNORM_BLOCK
        156 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B4x4,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_4x4_UNORM_BLOCK
        157 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B4x4,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_4x4_SRGB_BLOCK
        158 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B5x4,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_5x4_UNORM_BLOCK
        159 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B5x4,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_5x4_SRGB_BLOCK
        160 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B5x5,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_5x5_UNORM_BLOCK
        161 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B5x5,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_5x5_SRGB_BLOCK
        162 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B6x5,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_6x5_UNORM_BLOCK
        163 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B6x5,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_6x5_SRGB_BLOCK
        164 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B6x6,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_6x6_UNORM_BLOCK
        165 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B6x6,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_6x6_SRGB_BLOCK
        166 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B8x5,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_8x5_UNORM_BLOCK
        167 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B8x5,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_8x5_SRGB_BLOCK
        168 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B8x6,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_8x6_UNORM_BLOCK
        169 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B8x6,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_8x6_SRGB_BLOCK
        170 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B8x8,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_8x8_UNORM_BLOCK
        171 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B8x8,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_8x8_SRGB_BLOCK
        172 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x5,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_10x5_UNORM_BLOCK
        173 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x5,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_10x5_SRGB_BLOCK
        174 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x6,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_10x6_UNORM_BLOCK
        175 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x6,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_10x6_SRGB_BLOCK
        176 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x8,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_10x8_UNORM_BLOCK
        177 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x8,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_10x8_SRGB_BLOCK
        178 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x10,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_10x10_UNORM_BLOCK
        179 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B10x10,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_10x10_SRGB_BLOCK
        180 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B12x10,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_12x10_UNORM_BLOCK
        181 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B12x10,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_12x10_SRGB_BLOCK
        182 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B12x12,
            channel: wgpu::AstcChannel::Unorm,
        }), // DATA_FORMAT_ASTC_12x12_UNORM_BLOCK
        183 => Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B12x12,
            channel: wgpu::AstcChannel::UnormSrgb,
        }), // DATA_FORMAT_ASTC_12x12_SRGB_BLOCK
        _ => None,
    }
}

/// Depth/stencil formats carry no CPU-visible pixel copy in wgpu; texture
/// readback of these is rejected upstream of the copy.
pub fn is_depth_or_stencil(df: u32) -> bool {
    matches!(df, 123 | 124 | 125 | 126 | 128 | 129)
}

/// Compressed (block) formats need width/height rounded up to block size.
#[allow(clippy::manual_range_patterns)]
pub fn is_block_format(df: u32) -> bool {
    matches!(
        df,
        130 | 131
            | 132
            | 133
            | 134
            | 135
            | 136
            | 137
            | 138
            | 139
            | 140
            | 141
            | 142
            | 143
            | 144
            | 145
            | 146
            | 147
            | 148
            | 149
            | 150
            | 151
            | 152
            | 153
            | 154
            | 155
            | 156
            | 157
            | 158
            | 159
            | 160
            | 161
            | 162
            | 163
            | 164
            | 165
            | 166
            | 167
            | 168
            | 169
            | 170
            | 171
            | 172
            | 173
            | 174
            | 175
            | 176
            | 177
            | 178
            | 179
            | 180
            | 181
            | 182
            | 183
    )
}

/// Bytes per block (or per pixel for uncompressed formats).
pub fn format_bytes_per_block(df: u32) -> Option<u32> {
    data_format_to_wgpu(df).map(|f| f.block_copy_size(None).expect("block size"))
}

/// (block width, block height)
pub fn format_block_dims(df: u32) -> (u32, u32) {
    data_format_to_wgpu(df)
        .map(|f| f.block_dimensions())
        .unwrap_or((1, 1))
}

/// Debug name for a Godot DataFormat index (generated order).
pub fn data_format_name(df: u32) -> &'static str {
    const NAMES: [&str; 218] = [
        "DATA_FORMAT_R4G4_UNORM_PACK8",
        "DATA_FORMAT_R4G4B4A4_UNORM_PACK16",
        "DATA_FORMAT_B4G4R4A4_UNORM_PACK16",
        "DATA_FORMAT_R5G6B5_UNORM_PACK16",
        "DATA_FORMAT_B5G6R5_UNORM_PACK16",
        "DATA_FORMAT_R5G5B5A1_UNORM_PACK16",
        "DATA_FORMAT_B5G5R5A1_UNORM_PACK16",
        "DATA_FORMAT_A1R5G5B5_UNORM_PACK16",
        "DATA_FORMAT_R8_UNORM",
        "DATA_FORMAT_R8_SNORM",
        "DATA_FORMAT_R8_USCALED",
        "DATA_FORMAT_R8_SSCALED",
        "DATA_FORMAT_R8_UINT",
        "DATA_FORMAT_R8_SINT",
        "DATA_FORMAT_R8_SRGB",
        "DATA_FORMAT_R8G8_UNORM",
        "DATA_FORMAT_R8G8_SNORM",
        "DATA_FORMAT_R8G8_USCALED",
        "DATA_FORMAT_R8G8_SSCALED",
        "DATA_FORMAT_R8G8_UINT",
        "DATA_FORMAT_R8G8_SINT",
        "DATA_FORMAT_R8G8_SRGB",
        "DATA_FORMAT_R8G8B8_UNORM",
        "DATA_FORMAT_R8G8B8_SNORM",
        "DATA_FORMAT_R8G8B8_USCALED",
        "DATA_FORMAT_R8G8B8_SSCALED",
        "DATA_FORMAT_R8G8B8_UINT",
        "DATA_FORMAT_R8G8B8_SINT",
        "DATA_FORMAT_R8G8B8_SRGB",
        "DATA_FORMAT_B8G8R8_UNORM",
        "DATA_FORMAT_B8G8R8_SNORM",
        "DATA_FORMAT_B8G8R8_USCALED",
        "DATA_FORMAT_B8G8R8_SSCALED",
        "DATA_FORMAT_B8G8R8_UINT",
        "DATA_FORMAT_B8G8R8_SINT",
        "DATA_FORMAT_B8G8R8_SRGB",
        "DATA_FORMAT_R8G8B8A8_UNORM",
        "DATA_FORMAT_R8G8B8A8_SNORM",
        "DATA_FORMAT_R8G8B8A8_USCALED",
        "DATA_FORMAT_R8G8B8A8_SSCALED",
        "DATA_FORMAT_R8G8B8A8_UINT",
        "DATA_FORMAT_R8G8B8A8_SINT",
        "DATA_FORMAT_R8G8B8A8_SRGB",
        "DATA_FORMAT_B8G8R8A8_UNORM",
        "DATA_FORMAT_B8G8R8A8_SNORM",
        "DATA_FORMAT_B8G8R8A8_USCALED",
        "DATA_FORMAT_B8G8R8A8_SSCALED",
        "DATA_FORMAT_B8G8R8A8_UINT",
        "DATA_FORMAT_B8G8R8A8_SINT",
        "DATA_FORMAT_B8G8R8A8_SRGB",
        "DATA_FORMAT_A8B8G8R8_UNORM_PACK32",
        "DATA_FORMAT_A8B8G8R8_SNORM_PACK32",
        "DATA_FORMAT_A8B8G8R8_USCALED_PACK32",
        "DATA_FORMAT_A8B8G8R8_SSCALED_PACK32",
        "DATA_FORMAT_A8B8G8R8_UINT_PACK32",
        "DATA_FORMAT_A8B8G8R8_SINT_PACK32",
        "DATA_FORMAT_A8B8G8R8_SRGB_PACK32",
        "DATA_FORMAT_A2R10G10B10_UNORM_PACK32",
        "DATA_FORMAT_A2R10G10B10_SNORM_PACK32",
        "DATA_FORMAT_A2R10G10B10_USCALED_PACK32",
        "DATA_FORMAT_A2R10G10B10_SSCALED_PACK32",
        "DATA_FORMAT_A2R10G10B10_UINT_PACK32",
        "DATA_FORMAT_A2R10G10B10_SINT_PACK32",
        "DATA_FORMAT_A2B10G10R10_UNORM_PACK32",
        "DATA_FORMAT_A2B10G10R10_SNORM_PACK32",
        "DATA_FORMAT_A2B10G10R10_USCALED_PACK32",
        "DATA_FORMAT_A2B10G10R10_SSCALED_PACK32",
        "DATA_FORMAT_A2B10G10R10_UINT_PACK32",
        "DATA_FORMAT_A2B10G10R10_SINT_PACK32",
        "DATA_FORMAT_R16_UNORM",
        "DATA_FORMAT_R16_SNORM",
        "DATA_FORMAT_R16_USCALED",
        "DATA_FORMAT_R16_SSCALED",
        "DATA_FORMAT_R16_UINT",
        "DATA_FORMAT_R16_SINT",
        "DATA_FORMAT_R16_SFLOAT",
        "DATA_FORMAT_R16G16_UNORM",
        "DATA_FORMAT_R16G16_SNORM",
        "DATA_FORMAT_R16G16_USCALED",
        "DATA_FORMAT_R16G16_SSCALED",
        "DATA_FORMAT_R16G16_UINT",
        "DATA_FORMAT_R16G16_SINT",
        "DATA_FORMAT_R16G16_SFLOAT",
        "DATA_FORMAT_R16G16B16_UNORM",
        "DATA_FORMAT_R16G16B16_SNORM",
        "DATA_FORMAT_R16G16B16_USCALED",
        "DATA_FORMAT_R16G16B16_SSCALED",
        "DATA_FORMAT_R16G16B16_UINT",
        "DATA_FORMAT_R16G16B16_SINT",
        "DATA_FORMAT_R16G16B16_SFLOAT",
        "DATA_FORMAT_R16G16B16A16_UNORM",
        "DATA_FORMAT_R16G16B16A16_SNORM",
        "DATA_FORMAT_R16G16B16A16_USCALED",
        "DATA_FORMAT_R16G16B16A16_SSCALED",
        "DATA_FORMAT_R16G16B16A16_UINT",
        "DATA_FORMAT_R16G16B16A16_SINT",
        "DATA_FORMAT_R16G16B16A16_SFLOAT",
        "DATA_FORMAT_R32_UINT",
        "DATA_FORMAT_R32_SINT",
        "DATA_FORMAT_R32_SFLOAT",
        "DATA_FORMAT_R32G32_UINT",
        "DATA_FORMAT_R32G32_SINT",
        "DATA_FORMAT_R32G32_SFLOAT",
        "DATA_FORMAT_R32G32B32_UINT",
        "DATA_FORMAT_R32G32B32_SINT",
        "DATA_FORMAT_R32G32B32_SFLOAT",
        "DATA_FORMAT_R32G32B32A32_UINT",
        "DATA_FORMAT_R32G32B32A32_SINT",
        "DATA_FORMAT_R32G32B32A32_SFLOAT",
        "DATA_FORMAT_R64_UINT",
        "DATA_FORMAT_R64_SINT",
        "DATA_FORMAT_R64_SFLOAT",
        "DATA_FORMAT_R64G64_UINT",
        "DATA_FORMAT_R64G64_SINT",
        "DATA_FORMAT_R64G64_SFLOAT",
        "DATA_FORMAT_R64G64B64_UINT",
        "DATA_FORMAT_R64G64B64_SINT",
        "DATA_FORMAT_R64G64B64_SFLOAT",
        "DATA_FORMAT_R64G64B64A64_UINT",
        "DATA_FORMAT_R64G64B64A64_SINT",
        "DATA_FORMAT_R64G64B64A64_SFLOAT",
        "DATA_FORMAT_B10G11R11_UFLOAT_PACK32",
        "DATA_FORMAT_E5B9G9R9_UFLOAT_PACK32",
        "DATA_FORMAT_D16_UNORM",
        "DATA_FORMAT_X8_D24_UNORM_PACK32",
        "DATA_FORMAT_D32_SFLOAT",
        "DATA_FORMAT_S8_UINT",
        "DATA_FORMAT_D16_UNORM_S8_UINT",
        "DATA_FORMAT_D24_UNORM_S8_UINT",
        "DATA_FORMAT_D32_SFLOAT_S8_UINT",
        "DATA_FORMAT_BC1_RGB_UNORM_BLOCK",
        "DATA_FORMAT_BC1_RGB_SRGB_BLOCK",
        "DATA_FORMAT_BC1_RGBA_UNORM_BLOCK",
        "DATA_FORMAT_BC1_RGBA_SRGB_BLOCK",
        "DATA_FORMAT_BC2_UNORM_BLOCK",
        "DATA_FORMAT_BC2_SRGB_BLOCK",
        "DATA_FORMAT_BC3_UNORM_BLOCK",
        "DATA_FORMAT_BC3_SRGB_BLOCK",
        "DATA_FORMAT_BC4_UNORM_BLOCK",
        "DATA_FORMAT_BC4_SNORM_BLOCK",
        "DATA_FORMAT_BC5_UNORM_BLOCK",
        "DATA_FORMAT_BC5_SNORM_BLOCK",
        "DATA_FORMAT_BC6H_UFLOAT_BLOCK",
        "DATA_FORMAT_BC6H_SFLOAT_BLOCK",
        "DATA_FORMAT_BC7_UNORM_BLOCK",
        "DATA_FORMAT_BC7_SRGB_BLOCK",
        "DATA_FORMAT_ETC2_R8G8B8_UNORM_BLOCK",
        "DATA_FORMAT_ETC2_R8G8B8_SRGB_BLOCK",
        "DATA_FORMAT_ETC2_R8G8B8A1_UNORM_BLOCK",
        "DATA_FORMAT_ETC2_R8G8B8A1_SRGB_BLOCK",
        "DATA_FORMAT_ETC2_R8G8B8A8_UNORM_BLOCK",
        "DATA_FORMAT_ETC2_R8G8B8A8_SRGB_BLOCK",
        "DATA_FORMAT_EAC_R11_UNORM_BLOCK",
        "DATA_FORMAT_EAC_R11_SNORM_BLOCK",
        "DATA_FORMAT_EAC_R11G11_UNORM_BLOCK",
        "DATA_FORMAT_EAC_R11G11_SNORM_BLOCK",
        "DATA_FORMAT_ASTC_4x4_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_4x4_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_5x4_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_5x4_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_5x5_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_5x5_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_6x5_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_6x5_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_6x6_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_6x6_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_8x5_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_8x5_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_8x6_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_8x6_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_8x8_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_8x8_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_10x5_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_10x5_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_10x6_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_10x6_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_10x8_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_10x8_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_10x10_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_10x10_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_12x10_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_12x10_SRGB_BLOCK",
        "DATA_FORMAT_ASTC_12x12_UNORM_BLOCK",
        "DATA_FORMAT_ASTC_12x12_SRGB_BLOCK",
        "DATA_FORMAT_G8B8G8R8_422_UNORM",
        "DATA_FORMAT_B8G8R8G8_422_UNORM",
        "DATA_FORMAT_G8_B8_R8_3PLANE_420_UNORM",
        "DATA_FORMAT_G8_B8R8_2PLANE_420_UNORM",
        "DATA_FORMAT_G8_B8_R8_3PLANE_422_UNORM",
        "DATA_FORMAT_G8_B8R8_2PLANE_422_UNORM",
        "DATA_FORMAT_G8_B8_R8_3PLANE_444_UNORM",
        "DATA_FORMAT_R10X6_UNORM_PACK16",
        "DATA_FORMAT_R10X6G10X6_UNORM_2PACK16",
        "DATA_FORMAT_R10X6G10X6B10x6A10X6_UNORM_4PACK16",
        "DATA_FORMAT_G10X6B10x6G10X6R10X6_422_UNORM_4PACK16",
        "DATA_FORMAT_B10x6G10X6R10X6G10X6_422_UNORM_4PACK16",
        "DATA_FORMAT_G10X6_B10x6_R10X6_3PLANE_420_UNORM_3PACK16",
        "DATA_FORMAT_G10X6_B10x6R10X6_2PLANE_420_UNORM_3PACK16",
        "DATA_FORMAT_G10X6_B10x6_R10X6_3PLANE_422_UNORM_3PACK16",
        "DATA_FORMAT_G10X6_B10x6R10X6_2PLANE_422_UNORM_3PACK16",
        "DATA_FORMAT_G10X6_B10x6_R10X6_3PLANE_444_UNORM_3PACK16",
        "DATA_FORMAT_R12X4_UNORM_PACK16",
        "DATA_FORMAT_R12X4G12X4_UNORM_2PACK16",
        "DATA_FORMAT_R12X4G12X4B12X4A12X4_UNORM_4PACK16",
        "DATA_FORMAT_G12X4B12X4G12X4R12X4_422_UNORM_4PACK16",
        "DATA_FORMAT_B12X4G12X4R12X4G12X4_422_UNORM_4PACK16",
        "DATA_FORMAT_G12X4_B12X4_R12X4_3PLANE_420_UNORM_3PACK16",
        "DATA_FORMAT_G12X4_B12X4R12X4_2PLANE_420_UNORM_3PACK16",
        "DATA_FORMAT_G12X4_B12X4_R12X4_3PLANE_422_UNORM_3PACK16",
        "DATA_FORMAT_G12X4_B12X4R12X4_2PLANE_422_UNORM_3PACK16",
        "DATA_FORMAT_G12X4_B12X4_R12X4_3PLANE_444_UNORM_3PACK16",
        "DATA_FORMAT_G16B16G16R16_422_UNORM",
        "DATA_FORMAT_B16G16R16G16_422_UNORM",
        "DATA_FORMAT_G16_B16_R16_3PLANE_420_UNORM",
        "DATA_FORMAT_G16_B16R16_2PLANE_420_UNORM",
        "DATA_FORMAT_G16_B16_R16_3PLANE_422_UNORM",
        "DATA_FORMAT_G16_B16R16_2PLANE_422_UNORM",
        "DATA_FORMAT_G16_B16_R16_3PLANE_444_UNORM",
    ];
    NAMES.get(df as usize).copied().unwrap_or("UNKNOWN")
}

/// Re-emitted with concrete arms (kept separate for readability).
pub fn data_format_to_vertex_format(df: u32) -> Option<wgpu::VertexFormat> {
    match df {
        8 => Some(wgpu::VertexFormat::Unorm8), // DATA_FORMAT_R8_UNORM
        9 => Some(wgpu::VertexFormat::Snorm8), // DATA_FORMAT_R8_SNORM
        12 => Some(wgpu::VertexFormat::Uint8), // DATA_FORMAT_R8_UINT
        13 => Some(wgpu::VertexFormat::Sint8), // DATA_FORMAT_R8_SINT
        15 => Some(wgpu::VertexFormat::Unorm8x2), // DATA_FORMAT_R8G8_UNORM
        16 => Some(wgpu::VertexFormat::Snorm8x2), // DATA_FORMAT_R8G8_SNORM
        19 => Some(wgpu::VertexFormat::Uint8x2), // DATA_FORMAT_R8G8_UINT
        20 => Some(wgpu::VertexFormat::Sint8x2), // DATA_FORMAT_R8G8_SINT
        36 => Some(wgpu::VertexFormat::Unorm8x4), // DATA_FORMAT_R8G8B8A8_UNORM
        37 => Some(wgpu::VertexFormat::Snorm8x4), // DATA_FORMAT_R8G8B8A8_SNORM
        40 => Some(wgpu::VertexFormat::Uint8x4), // DATA_FORMAT_R8G8B8A8_UINT
        41 => Some(wgpu::VertexFormat::Sint8x4), // DATA_FORMAT_R8G8B8A8_SINT
        43 => Some(wgpu::VertexFormat::Unorm8x4), // DATA_FORMAT_B8G8R8A8_UNORM
        50 => Some(wgpu::VertexFormat::Unorm8x4), // DATA_FORMAT_A8B8G8R8_UNORM_PACK32
        54 => Some(wgpu::VertexFormat::Uint8x4), // DATA_FORMAT_A8B8G8R8_UINT_PACK32
        63 => Some(wgpu::VertexFormat::Unorm10_10_10_2), // DATA_FORMAT_A2B10G10R10_UNORM_PACK32
        69 => Some(wgpu::VertexFormat::Unorm16), // DATA_FORMAT_R16_UNORM
        70 => Some(wgpu::VertexFormat::Snorm16), // DATA_FORMAT_R16_SNORM
        73 => Some(wgpu::VertexFormat::Uint16), // DATA_FORMAT_R16_UINT
        74 => Some(wgpu::VertexFormat::Sint16), // DATA_FORMAT_R16_SINT
        75 => Some(wgpu::VertexFormat::Float16), // DATA_FORMAT_R16_SFLOAT
        76 => Some(wgpu::VertexFormat::Unorm16x2), // DATA_FORMAT_R16G16_UNORM
        77 => Some(wgpu::VertexFormat::Snorm16x2), // DATA_FORMAT_R16G16_SNORM
        80 => Some(wgpu::VertexFormat::Uint16x2), // DATA_FORMAT_R16G16_UINT
        81 => Some(wgpu::VertexFormat::Sint16x2), // DATA_FORMAT_R16G16_SINT
        82 => Some(wgpu::VertexFormat::Float16x2), // DATA_FORMAT_R16G16_SFLOAT
        90 => Some(wgpu::VertexFormat::Unorm16x4), // DATA_FORMAT_R16G16B16A16_UNORM
        91 => Some(wgpu::VertexFormat::Snorm16x4), // DATA_FORMAT_R16G16B16A16_SNORM
        94 => Some(wgpu::VertexFormat::Uint16x4), // DATA_FORMAT_R16G16B16A16_UINT
        95 => Some(wgpu::VertexFormat::Sint16x4), // DATA_FORMAT_R16G16B16A16_SINT
        96 => Some(wgpu::VertexFormat::Float16x4), // DATA_FORMAT_R16G16B16A16_SFLOAT
        97 => Some(wgpu::VertexFormat::Uint32), // DATA_FORMAT_R32_UINT
        98 => Some(wgpu::VertexFormat::Sint32), // DATA_FORMAT_R32_SINT
        99 => Some(wgpu::VertexFormat::Float32), // DATA_FORMAT_R32_SFLOAT
        100 => Some(wgpu::VertexFormat::Uint32x2), // DATA_FORMAT_R32G32_UINT
        101 => Some(wgpu::VertexFormat::Sint32x2), // DATA_FORMAT_R32G32_SINT
        102 => Some(wgpu::VertexFormat::Float32x2), // DATA_FORMAT_R32G32_SFLOAT
        103 => Some(wgpu::VertexFormat::Uint32x3), // DATA_FORMAT_R32G32B32_UINT
        104 => Some(wgpu::VertexFormat::Sint32x3), // DATA_FORMAT_R32G32B32_SINT
        105 => Some(wgpu::VertexFormat::Float32x3), // DATA_FORMAT_R32G32B32_SFLOAT
        106 => Some(wgpu::VertexFormat::Uint32x4), // DATA_FORMAT_R32G32B32A32_UINT
        107 => Some(wgpu::VertexFormat::Sint32x4), // DATA_FORMAT_R32G32B32A32_SINT
        108 => Some(wgpu::VertexFormat::Float32x4), // DATA_FORMAT_R32G32B32A32_SFLOAT
        _ => None,
    }
}
