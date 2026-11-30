use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataType {
    Void,
    Bool,
    BVec2,
    BVec3,
    BVec4,
    Int,
    IVec2,
    IVec3,
    IVec4,
    UInt,
    UVec2,
    UVec3,
    UVec4,
    Float,
    Vec2,
    Vec3,
    Vec4,
    Mat2,
    Mat3,
    Mat4,
    Sampler2D,
    ISampler2D,
    USampler2D,
    Sampler2DArray,
    ISampler2DArray,
    USampler2DArray,
    Sampler3D,
    ISampler3D,
    USampler3D,
    SamplerCube,
    ISamplerCube,
    USamplerCube,
    SamplerCubeArray,
    ISamplerCubeArray,
    USamplerCubeArray,
}

impl DataType {
    pub fn from_name(name: &str) -> Option<DataType> {
        let t = match name {
            "void" => DataType::Void,
            "bool" => DataType::Bool,
            "bvec2" => DataType::BVec2,
            "bvec3" => DataType::BVec3,
            "bvec4" => DataType::BVec4,
            "int" => DataType::Int,
            "ivec2" => DataType::IVec2,
            "ivec3" => DataType::IVec3,
            "ivec4" => DataType::IVec4,
            "uint" => DataType::UInt,
            "uvec2" => DataType::UVec2,
            "uvec3" => DataType::UVec3,
            "uvec4" => DataType::UVec4,
            "float" => DataType::Float,
            "vec2" => DataType::Vec2,
            "vec3" => DataType::Vec3,
            "vec4" => DataType::Vec4,
            "mat2" => DataType::Mat2,
            "mat3" => DataType::Mat3,
            "mat4" => DataType::Mat4,
            "sampler2D" => DataType::Sampler2D,
            "isampler2D" => DataType::ISampler2D,
            "usampler2D" => DataType::USampler2D,
            "sampler2DArray" => DataType::Sampler2DArray,
            "isampler2DArray" => DataType::ISampler2DArray,
            "usampler2DArray" => DataType::USampler2DArray,
            "sampler3D" => DataType::Sampler3D,
            "isampler3D" => DataType::ISampler3D,
            "usampler3D" => DataType::USampler3D,
            "samplerCube" => DataType::SamplerCube,
            "isamplerCube" => DataType::ISamplerCube,
            "usamplerCube" => DataType::USamplerCube,
            "samplerCubeArray" => DataType::SamplerCubeArray,
            "isamplerCubeArray" => DataType::ISamplerCubeArray,
            "usamplerCubeArray" => DataType::USamplerCubeArray,
            _ => return None,
        };
        Some(t)
    }

    pub fn name(self) -> &'static str {
        match self {
            DataType::Void => "void",
            DataType::Bool => "bool",
            DataType::BVec2 => "bvec2",
            DataType::BVec3 => "bvec3",
            DataType::BVec4 => "bvec4",
            DataType::Int => "int",
            DataType::IVec2 => "ivec2",
            DataType::IVec3 => "ivec3",
            DataType::IVec4 => "ivec4",
            DataType::UInt => "uint",
            DataType::UVec2 => "uvec2",
            DataType::UVec3 => "uvec3",
            DataType::UVec4 => "uvec4",
            DataType::Float => "float",
            DataType::Vec2 => "vec2",
            DataType::Vec3 => "vec3",
            DataType::Vec4 => "vec4",
            DataType::Mat2 => "mat2",
            DataType::Mat3 => "mat3",
            DataType::Mat4 => "mat4",
            DataType::Sampler2D => "sampler2D",
            DataType::ISampler2D => "isampler2D",
            DataType::USampler2D => "usampler2D",
            DataType::Sampler2DArray => "sampler2DArray",
            DataType::ISampler2DArray => "isampler2DArray",
            DataType::USampler2DArray => "usampler2DArray",
            DataType::Sampler3D => "sampler3D",
            DataType::ISampler3D => "isampler3D",
            DataType::USampler3D => "usampler3D",
            DataType::SamplerCube => "samplerCube",
            DataType::ISamplerCube => "isamplerCube",
            DataType::USamplerCube => "usamplerCube",
            DataType::SamplerCubeArray => "samplerCubeArray",
            DataType::ISamplerCubeArray => "isamplerCubeArray",
            DataType::USamplerCubeArray => "usamplerCubeArray",
        }
    }

    pub fn is_sampler(self) -> bool {
        matches!(
            self,
            DataType::Sampler2D
                | DataType::ISampler2D
                | DataType::USampler2D
                | DataType::Sampler2DArray
                | DataType::ISampler2DArray
                | DataType::USampler2DArray
                | DataType::Sampler3D
                | DataType::ISampler3D
                | DataType::USampler3D
                | DataType::SamplerCube
                | DataType::ISamplerCube
                | DataType::USamplerCube
                | DataType::SamplerCubeArray
                | DataType::ISamplerCubeArray
                | DataType::USamplerCubeArray
        )
    }

    pub fn is_vector(self) -> bool {
        matches!(
            self,
            DataType::BVec2
                | DataType::BVec3
                | DataType::BVec4
                | DataType::IVec2
                | DataType::IVec3
                | DataType::IVec4
                | DataType::UVec2
                | DataType::UVec3
                | DataType::UVec4
                | DataType::Vec2
                | DataType::Vec3
                | DataType::Vec4
        )
    }

    pub fn is_matrix(self) -> bool {
        matches!(self, DataType::Mat2 | DataType::Mat3 | DataType::Mat4)
    }

    pub fn is_numeric(self) -> bool {
        !matches!(self, DataType::Void) && !self.is_sampler()
    }

    pub fn component_count(self) -> usize {
        match self {
            DataType::Bool | DataType::Int | DataType::UInt | DataType::Float => 1,
            DataType::BVec2 | DataType::IVec2 | DataType::UVec2 | DataType::Vec2 => 2,
            DataType::BVec3 | DataType::IVec3 | DataType::UVec3 | DataType::Vec3 => 3,
            DataType::BVec4 | DataType::IVec4 | DataType::UVec4 | DataType::Vec4 => 4,
            DataType::Mat2 => 2,
            DataType::Mat3 => 3,
            DataType::Mat4 => 4,
            DataType::Void => 0,
            _ => 1,
        }
    }

    pub fn vector_of(self, count: usize) -> DataType {
        match count {
            1 => self,
            2 => match self {
                DataType::Bool => DataType::BVec2,
                DataType::Int => DataType::IVec2,
                DataType::UInt => DataType::UVec2,
                _ => DataType::Vec2,
            },
            3 => match self {
                DataType::Bool => DataType::BVec3,
                DataType::Int => DataType::IVec3,
                DataType::UInt => DataType::UVec3,
                _ => DataType::Vec3,
            },
            _ => match self {
                DataType::Bool => DataType::BVec4,
                DataType::Int => DataType::IVec4,
                DataType::UInt => DataType::UVec4,
                _ => DataType::Vec4,
            },
        }
    }

    pub fn scalar_kind(self) -> ScalarKind {
        match self {
            DataType::Bool | DataType::BVec2 | DataType::BVec3 | DataType::BVec4 => {
                ScalarKind::Bool
            }
            DataType::Int | DataType::IVec2 | DataType::IVec3 | DataType::IVec4 => ScalarKind::Int,
            DataType::UInt | DataType::UVec2 | DataType::UVec3 | DataType::UVec4 => {
                ScalarKind::Uint
            }
            _ => ScalarKind::Float,
        }
    }

    pub fn wgsl_type(self) -> &'static str {
        match self {
            DataType::Void => "",
            DataType::Bool => "bool",
            DataType::BVec2 => "vec2<bool>",
            DataType::BVec3 => "vec3<bool>",
            DataType::BVec4 => "vec4<bool>",
            DataType::Int => "i32",
            DataType::IVec2 => "vec2<i32>",
            DataType::IVec3 => "vec3<i32>",
            DataType::IVec4 => "vec4<i32>",
            DataType::UInt => "u32",
            DataType::UVec2 => "vec2<u32>",
            DataType::UVec3 => "vec3<u32>",
            DataType::UVec4 => "vec4<u32>",
            DataType::Float => "f32",
            DataType::Vec2 => "vec2<f32>",
            DataType::Vec3 => "vec3<f32>",
            DataType::Vec4 => "vec4<f32>",
            DataType::Mat2 => "mat2x2<f32>",
            DataType::Mat3 => "mat3x3<f32>",
            DataType::Mat4 => "mat4x4<f32>",
            DataType::Sampler2D => "texture_2d<f32>",
            DataType::ISampler2D => "texture_2d<i32>",
            DataType::USampler2D => "texture_2d<u32>",
            DataType::Sampler2DArray => "texture_2d_array<f32>",
            DataType::ISampler2DArray => "texture_2d_array<i32>",
            DataType::USampler2DArray => "texture_2d_array<u32>",
            DataType::Sampler3D => "texture_3d<f32>",
            DataType::ISampler3D => "texture_3d<i32>",
            DataType::USampler3D => "texture_3d<u32>",
            DataType::SamplerCube => "texture_cube<f32>",
            DataType::ISamplerCube => "texture_cube<i32>",
            DataType::USamplerCube => "texture_cube<u32>",
            DataType::SamplerCubeArray => "texture_cube_array<f32>",
            DataType::ISamplerCubeArray => "texture_cube_array<i32>",
            DataType::USamplerCubeArray => "texture_cube_array<u32>",
        }
    }

    pub fn code(self) -> u32 {
        match self {
            DataType::Void => 0,
            DataType::Bool => 1,
            DataType::BVec2 => 2,
            DataType::BVec3 => 3,
            DataType::BVec4 => 4,
            DataType::Int => 5,
            DataType::IVec2 => 6,
            DataType::IVec3 => 7,
            DataType::IVec4 => 8,
            DataType::UInt => 9,
            DataType::UVec2 => 10,
            DataType::UVec3 => 11,
            DataType::UVec4 => 12,
            DataType::Float => 13,
            DataType::Vec2 => 14,
            DataType::Vec3 => 15,
            DataType::Vec4 => 16,
            DataType::Mat2 => 17,
            DataType::Mat3 => 18,
            DataType::Mat4 => 19,
            DataType::Sampler2D => 20,
            DataType::ISampler2D => 21,
            DataType::USampler2D => 22,
            DataType::Sampler2DArray => 23,
            DataType::ISampler2DArray => 24,
            DataType::USampler2DArray => 25,
            DataType::Sampler3D => 26,
            DataType::ISampler3D => 27,
            DataType::USampler3D => 28,
            DataType::SamplerCube => 29,
            DataType::ISamplerCube => 30,
            DataType::USamplerCube => 31,
            DataType::SamplerCubeArray => 32,
            DataType::ISamplerCubeArray => 33,
            DataType::USamplerCubeArray => 34,
        }
    }

    pub fn uniform_align(self) -> u32 {
        match self {
            DataType::Bool | DataType::Int | DataType::UInt | DataType::Float => 4,
            DataType::BVec2 | DataType::IVec2 | DataType::UVec2 | DataType::Vec2 => 8,
            DataType::Mat2 => 8,
            DataType::BVec3
            | DataType::IVec3
            | DataType::UVec3
            | DataType::Vec3
            | DataType::BVec4
            | DataType::IVec4
            | DataType::UVec4
            | DataType::Vec4
            | DataType::Mat3
            | DataType::Mat4 => 16,
            _ => 16,
        }
    }

    pub fn uniform_size(self) -> u32 {
        match self {
            DataType::Bool | DataType::Int | DataType::UInt | DataType::Float => 4,
            DataType::BVec2 | DataType::IVec2 | DataType::UVec2 | DataType::Vec2 => 8,
            DataType::BVec3 | DataType::IVec3 | DataType::UVec3 | DataType::Vec3 => 12,
            DataType::BVec4 | DataType::IVec4 | DataType::UVec4 | DataType::Vec4 => 16,
            DataType::Mat2 => 16,
            DataType::Mat3 => 48,
            DataType::Mat4 => 64,
            _ => 16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarKind {
    Bool,
    Int,
    Uint,
    Float,
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
