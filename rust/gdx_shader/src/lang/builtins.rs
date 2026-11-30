use super::ast::{Hint, ShaderMode, Stage};
use super::types::DataType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinScope {
    VertexInput,
    VertexGlobal,
    VertexOutput,
    FragmentInput,
    FragmentGlobal,
    FragmentOutput,
}

#[derive(Debug, Clone, Copy)]
pub struct BuiltinVar {
    pub name: &'static str,
    pub ty: DataType,
    pub scope: BuiltinScope,
    pub location: u32,
    pub writable: bool,
    pub flat: bool,
}

const fn v(name: &'static str, ty: DataType, scope: BuiltinScope, location: u32) -> BuiltinVar {
    BuiltinVar {
        name,
        ty,
        scope,
        location,
        writable: false,
        flat: false,
    }
}

const fn out(name: &'static str, ty: DataType, scope: BuiltinScope, location: u32) -> BuiltinVar {
    BuiltinVar {
        name,
        ty,
        scope,
        location,
        writable: true,
        flat: false,
    }
}

pub static CANVAS_ITEM_BUILTINS: &[BuiltinVar] = &[
    v("VERTEX", DataType::Vec2, BuiltinScope::VertexInput, 0),
    v("UV", DataType::Vec2, BuiltinScope::VertexInput, 1),
    v("COLOR", DataType::Vec4, BuiltinScope::VertexInput, 2),
    v("POINT_SIZE", DataType::Float, BuiltinScope::VertexInput, 3),
    v("TIME", DataType::Float, BuiltinScope::VertexGlobal, 0),
    v("FRAGCOORD", DataType::Vec2, BuiltinScope::FragmentInput, 0),
    v("SCREEN_UV", DataType::Vec2, BuiltinScope::FragmentInput, 1),
    v(
        "SCREEN_PIXEL_SIZE",
        DataType::Vec2,
        BuiltinScope::FragmentInput,
        2,
    ),
    v(
        "POINT_COORD",
        DataType::Vec2,
        BuiltinScope::FragmentInput,
        3,
    ),
    v("UV", DataType::Vec2, BuiltinScope::FragmentInput, 4),
    v("COLOR", DataType::Vec4, BuiltinScope::FragmentInput, 5),
    v(
        "SCREEN_TIME",
        DataType::Float,
        BuiltinScope::FragmentGlobal,
        0,
    ),
    out("COLOR", DataType::Vec4, BuiltinScope::FragmentOutput, 0),
];

pub static SPATIAL_BUILTINS: &[BuiltinVar] = &[
    v("VERTEX", DataType::Vec3, BuiltinScope::VertexInput, 0),
    v("NORMAL", DataType::Vec3, BuiltinScope::VertexInput, 1),
    v("TANGENT", DataType::Vec3, BuiltinScope::VertexInput, 2),
    v("BINORMAL", DataType::Vec3, BuiltinScope::VertexInput, 3),
    v("UV", DataType::Vec2, BuiltinScope::VertexInput, 4),
    v("UV2", DataType::Vec2, BuiltinScope::VertexInput, 5),
    v("COLOR", DataType::Vec4, BuiltinScope::VertexInput, 6),
    v(
        "MODEL_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        0,
    ),
    v(
        "INV_MODEL_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        1,
    ),
    v(
        "MODELVIEW_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        2,
    ),
    v(
        "INV_MODELVIEW_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        3,
    ),
    v(
        "PROJECTION_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        4,
    ),
    v(
        "INV_PROJECTION_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        5,
    ),
    v("VIEW_MATRIX", DataType::Mat4, BuiltinScope::VertexGlobal, 6),
    v(
        "INV_VIEW_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        7,
    ),
    v(
        "MODEL_NORMAL_MATRIX",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        8,
    ),
    v(
        "CAMERA_POSITION_WORLD",
        DataType::Vec3,
        BuiltinScope::VertexGlobal,
        9,
    ),
    v("INSTANCE_ID", DataType::Int, BuiltinScope::VertexGlobal, 10),
    v(
        "INSTANCE_CUSTOM",
        DataType::Vec4,
        BuiltinScope::VertexGlobal,
        11,
    ),
    v(
        "INSTANCE_TRANSFORM",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        12,
    ),
    v("FRAGCOORD", DataType::Vec2, BuiltinScope::FragmentInput, 0),
    v("SCREEN_UV", DataType::Vec2, BuiltinScope::FragmentInput, 1),
    v("VIEW", DataType::Vec3, BuiltinScope::FragmentInput, 2),
    v("UV", DataType::Vec2, BuiltinScope::FragmentInput, 3),
    v("UV2", DataType::Vec2, BuiltinScope::FragmentInput, 4),
    v("COLOR", DataType::Vec4, BuiltinScope::FragmentInput, 5),
    v("TIME", DataType::Float, BuiltinScope::FragmentGlobal, 0),
    out("ALBEDO", DataType::Vec4, BuiltinScope::FragmentOutput, 0),
    out("ALPHA", DataType::Float, BuiltinScope::FragmentOutput, 1),
    out("METALLIC", DataType::Float, BuiltinScope::FragmentOutput, 2),
    out("SPECULAR", DataType::Float, BuiltinScope::FragmentOutput, 3),
    out(
        "ROUGHNESS",
        DataType::Float,
        BuiltinScope::FragmentOutput,
        4,
    ),
    out("RIM", DataType::Float, BuiltinScope::FragmentOutput, 5),
    out("RIM_TINT", DataType::Float, BuiltinScope::FragmentOutput, 6),
    out(
        "CLEARCOAT",
        DataType::Float,
        BuiltinScope::FragmentOutput,
        7,
    ),
    out(
        "CLEARCOAT_GLOSS",
        DataType::Float,
        BuiltinScope::FragmentOutput,
        8,
    ),
    out(
        "ANISOTROPY",
        DataType::Float,
        BuiltinScope::FragmentOutput,
        9,
    ),
    out(
        "ANISOTROPY_FLOW",
        DataType::Vec2,
        BuiltinScope::FragmentOutput,
        10,
    ),
    out(
        "SSS_STRENGTH",
        DataType::Float,
        BuiltinScope::FragmentOutput,
        11,
    ),
    out(
        "BACKLIGHT",
        DataType::Float,
        BuiltinScope::FragmentOutput,
        12,
    ),
    out("AO", DataType::Float, BuiltinScope::FragmentOutput, 13),
    out(
        "AO_LIGHT_AFFECT",
        DataType::Float,
        BuiltinScope::FragmentOutput,
        14,
    ),
    out("EMISSION", DataType::Vec3, BuiltinScope::FragmentOutput, 15),
];

pub static SKY_BUILTINS: &[BuiltinVar] = &[
    v("FRAGCOORD", DataType::Vec2, BuiltinScope::FragmentInput, 0),
    v("SCREEN_UV", DataType::Vec2, BuiltinScope::FragmentInput, 1),
    v("TIME", DataType::Float, BuiltinScope::FragmentGlobal, 0),
    v(
        "LIGHT0_ENERGY",
        DataType::Float,
        BuiltinScope::FragmentGlobal,
        1,
    ),
    v(
        "LIGHT0_COLOR",
        DataType::Vec4,
        BuiltinScope::FragmentGlobal,
        2,
    ),
    v(
        "LIGHT0_ENABLE",
        DataType::Bool,
        BuiltinScope::FragmentGlobal,
        3,
    ),
    v(
        "LIGHT1_ENERGY",
        DataType::Float,
        BuiltinScope::FragmentGlobal,
        4,
    ),
    v(
        "LIGHT1_COLOR",
        DataType::Vec4,
        BuiltinScope::FragmentGlobal,
        5,
    ),
    v(
        "LIGHT1_ENABLE",
        DataType::Bool,
        BuiltinScope::FragmentGlobal,
        6,
    ),
    v(
        "LIGHT2_ENERGY",
        DataType::Float,
        BuiltinScope::FragmentGlobal,
        7,
    ),
    v(
        "LIGHT2_COLOR",
        DataType::Vec4,
        BuiltinScope::FragmentGlobal,
        8,
    ),
    v(
        "LIGHT2_ENABLE",
        DataType::Bool,
        BuiltinScope::FragmentGlobal,
        9,
    ),
    v(
        "LIGHT3_ENERGY",
        DataType::Float,
        BuiltinScope::FragmentGlobal,
        10,
    ),
    v(
        "LIGHT3_COLOR",
        DataType::Vec4,
        BuiltinScope::FragmentGlobal,
        11,
    ),
    v(
        "LIGHT3_ENABLE",
        DataType::Bool,
        BuiltinScope::FragmentGlobal,
        12,
    ),
    out("EYEDIR", DataType::Vec3, BuiltinScope::FragmentOutput, 0),
    out(
        "LIGHT0_DIRECTION",
        DataType::Vec3,
        BuiltinScope::FragmentOutput,
        1,
    ),
    out(
        "LIGHT1_DIRECTION",
        DataType::Vec3,
        BuiltinScope::FragmentOutput,
        2,
    ),
    out(
        "LIGHT2_DIRECTION",
        DataType::Vec3,
        BuiltinScope::FragmentOutput,
        3,
    ),
    out(
        "LIGHT3_DIRECTION",
        DataType::Vec3,
        BuiltinScope::FragmentOutput,
        4,
    ),
];

pub static FOG_BUILTINS: &[BuiltinVar] = &[
    v("FRAGCOORD", DataType::Vec2, BuiltinScope::FragmentInput, 0),
    v("SCREEN_UV", DataType::Vec2, BuiltinScope::FragmentInput, 1),
    v("EYEDIR", DataType::Vec3, BuiltinScope::FragmentInput, 2),
    v("TIME", DataType::Float, BuiltinScope::FragmentGlobal, 0),
    out("COLOR", DataType::Vec4, BuiltinScope::FragmentOutput, 0),
];

pub static PARTICLES_BUILTINS: &[BuiltinVar] = &[
    v("VERTEX", DataType::Vec3, BuiltinScope::VertexInput, 0),
    v("COLOR", DataType::Vec4, BuiltinScope::VertexInput, 1),
    v("UV", DataType::Vec2, BuiltinScope::VertexInput, 2),
    v("CUSTOM", DataType::Vec4, BuiltinScope::VertexInput, 3),
    v(
        "PARTICLE_TRANSFORM",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        0,
    ),
    v(
        "EMISSION_TRANSFORM",
        DataType::Mat4,
        BuiltinScope::VertexGlobal,
        1,
    ),
    v("TIME", DataType::Float, BuiltinScope::VertexGlobal, 2),
    out("COLOR", DataType::Vec4, BuiltinScope::FragmentOutput, 0),
];

pub fn builtins_for(mode: ShaderMode) -> &'static [BuiltinVar] {
    match mode {
        ShaderMode::CanvasItem => CANVAS_ITEM_BUILTINS,
        ShaderMode::Spatial => SPATIAL_BUILTINS,
        ShaderMode::Sky => SKY_BUILTINS,
        ShaderMode::Fog => FOG_BUILTINS,
        ShaderMode::Particles => PARTICLES_BUILTINS,
    }
}

pub fn find_builtin(mode: ShaderMode, name: &str) -> Option<&'static BuiltinVar> {
    builtins_for(mode).iter().find(|b| b.name == name)
}

pub fn builtin_in_scope(
    mode: ShaderMode,
    name: &str,
    scope: BuiltinScope,
) -> Option<&'static BuiltinVar> {
    builtins_for(mode)
        .iter()
        .find(|b| b.name == name && b.scope == scope)
}

pub fn is_writable_builtin(mode: ShaderMode, name: &str, stage: Stage) -> bool {
    let scope = match stage {
        Stage::Vertex => BuiltinScope::VertexOutput,
        Stage::Fragment => BuiltinScope::FragmentOutput,
        _ => return false,
    };
    builtin_in_scope(mode, name, scope)
        .map(|b| b.writable)
        .unwrap_or(false)
}

pub fn builtin_value_type(mode: ShaderMode, name: &str, stage: Stage) -> Option<DataType> {
    let scopes: &[BuiltinScope] = match stage {
        Stage::Vertex => &[
            BuiltinScope::VertexInput,
            BuiltinScope::VertexGlobal,
            BuiltinScope::VertexOutput,
        ],
        Stage::Fragment => &[
            BuiltinScope::FragmentInput,
            BuiltinScope::FragmentGlobal,
            BuiltinScope::FragmentOutput,
        ],
        _ => &[],
    };
    for scope in scopes {
        if let Some(b) = builtin_in_scope(mode, name, *scope) {
            return Some(b.ty);
        }
    }
    None
}

pub fn hint_is_texture_source(hint: &Hint) -> bool {
    matches!(
        hint,
        Hint::ScreenTexture
            | Hint::NormalRoughnessTexture
            | Hint::DepthTexture
            | Hint::TransmissionTexture
            | Hint::RefractionTexture
    )
}

pub fn builtin_call_return(name: &str, args: &[DataType]) -> Option<DataType> {
    let arg0 = args.first().copied();
    let ret = match name {
        "abs" | "sign" | "floor" | "ceil" | "trunc" | "round" | "roundi" | "roundf" | "fract"
        | "mod" | "min" | "max" | "clamp" | "saturate" | "step" | "smoothstep" | "mix" | "pow"
        | "exp" | "exp2" | "log" | "log2" | "sqrt" | "inversesqrt" | "distance" | "dot"
        | "length" | "normalize" | "reflect" | "refract" | "faceforward" | "dFdx" | "dFdy"
        | "fwidth" | "atan2" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh"
        | "cosh" | "tanh" | "degrees" | "radians" => arg0?,
        "cross" => DataType::Vec3,
        "determinant" => DataType::Float,
        "inverse" | "transpose" => arg0?,
        "all" | "any" | "not" | "is_equal_approx" | "is_zero_approx" => DataType::Bool,
        "floatBitsToInt" => DataType::Int,
        "floatBitsToUint" => DataType::UInt,
        "intBitsToFloat" | "uintBitsToFloat" => DataType::Float,
        "rgb2hsv" | "hsv2rgb" => DataType::Vec3,
        "srgb_to_linear" | "linear_to_srgb" => arg0?,
        "texture" | "textureLod" | "textureGrad" | "textureProj" => match arg0? {
            DataType::ISampler2D
            | DataType::ISampler2DArray
            | DataType::ISampler3D
            | DataType::ISamplerCube
            | DataType::ISamplerCubeArray => DataType::IVec4,
            DataType::USampler2D
            | DataType::USampler2DArray
            | DataType::USampler3D
            | DataType::USamplerCube
            | DataType::USamplerCubeArray => DataType::UVec4,
            _ => DataType::Vec4,
        },
        "textureSize" => DataType::IVec2,
        "texelFetch" => match arg0? {
            DataType::ISampler2D | DataType::ISampler3D => DataType::IVec4,
            DataType::USampler2D | DataType::USampler3D => DataType::UVec4,
            _ => DataType::Vec4,
        },
        "textureQueryLod" => DataType::Vec2,
        "fma" => arg0?,
        _ => return None,
    };
    Some(ret)
}

pub fn is_builtin_function(name: &str) -> bool {
    if DataType::from_name(name).is_some() {
        return true;
    }
    matches!(
        name,
        "abs"
            | "sign"
            | "floor"
            | "ceil"
            | "trunc"
            | "round"
            | "roundi"
            | "roundf"
            | "fract"
            | "mod"
            | "min"
            | "max"
            | "clamp"
            | "saturate"
            | "step"
            | "smoothstep"
            | "mix"
            | "pow"
            | "exp"
            | "exp2"
            | "log"
            | "log2"
            | "sqrt"
            | "inversesqrt"
            | "determinant"
            | "inverse"
            | "transpose"
            | "faceforward"
            | "refract"
            | "distance"
            | "dot"
            | "cross"
            | "normalize"
            | "length"
            | "reflect"
            | "all"
            | "any"
            | "not"
            | "floatBitsToInt"
            | "floatBitsToUint"
            | "intBitsToFloat"
            | "uintBitsToFloat"
            | "rgb2hsv"
            | "hsv2rgb"
            | "srgb_to_linear"
            | "linear_to_srgb"
            | "texture"
            | "textureLod"
            | "textureGrad"
            | "textureProj"
            | "textureSize"
            | "texelFetch"
            | "textureQueryLod"
            | "dFdx"
            | "dFdy"
            | "fwidth"
            | "fma"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "atan2"
            | "sinh"
            | "cosh"
            | "tanh"
            | "is_equal_approx"
            | "is_zero_approx"
            | "degrees"
            | "radians"
    )
}
