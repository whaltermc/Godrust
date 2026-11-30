use super::types::DataType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderMode {
    CanvasItem,
    Spatial,
    Sky,
    Fog,
    Particles,
}

impl ShaderMode {
    pub fn from_name(name: &str) -> Option<ShaderMode> {
        let m = match name {
            "canvas_item" => ShaderMode::CanvasItem,
            "spatial" => ShaderMode::Spatial,
            "sky" => ShaderMode::Sky,
            "fog" => ShaderMode::Fog,
            "particles" => ShaderMode::Particles,
            _ => return None,
        };
        Some(m)
    }

    pub fn name(self) -> &'static str {
        match self {
            ShaderMode::CanvasItem => "canvas_item",
            ShaderMode::Spatial => "spatial",
            ShaderMode::Sky => "sky",
            ShaderMode::Fog => "fog",
            ShaderMode::Particles => "particles",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Vertex,
    Fragment,
    Light,
    Compute,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Vertex => "vertex",
            Stage::Fragment => "fragment",
            Stage::Light => "light",
            Stage::Compute => "compute",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Hint {
    SourceColor,
    Alpha,
    AlphaScissorThreshold,
    Range {
        min: f64,
        max: f64,
        step: Option<f64>,
    },
    Portability,
    DefaultBlack,
    DefaultWhite,
    DefaultTransparent,
    Normal,
    Tangent,
    Anisotropy,
    Roughness,
    Metallic,
    Specular,
    Color,
    InstanceColor,
    InstanceCustom,
    ScreenTexture,
    NormalRoughnessTexture,
    DepthTexture,
    TransmissionTexture,
    RefractionTexture,
    RefractionTextureAmount,
    ScreenCoords,
    FilterNearest,
    FilterLinear,
    FilterMipmap,
    FilterLinearMipmap,
    FilterAnisotropic,
    RepeatEnable,
    RepeatDisable,
    Unknown(String),
}

impl Hint {
    pub fn name(&self) -> &str {
        match self {
            Hint::SourceColor => "source_color",
            Hint::Alpha => "alpha",
            Hint::AlphaScissorThreshold => "alpha_scissor_threshold",
            Hint::Range { .. } => "range",
            Hint::Portability => "portability",
            Hint::DefaultBlack => "default_black",
            Hint::DefaultWhite => "default_white",
            Hint::DefaultTransparent => "default_transparent",
            Hint::Normal => "normal",
            Hint::Tangent => "tangent",
            Hint::Anisotropy => "anisotropy",
            Hint::Roughness => "roughness",
            Hint::Metallic => "metallic",
            Hint::Specular => "specular",
            Hint::Color => "color",
            Hint::InstanceColor => "instance_color",
            Hint::InstanceCustom => "instance_custom",
            Hint::ScreenTexture => "screen_texture",
            Hint::NormalRoughnessTexture => "normal_roughness_texture",
            Hint::DepthTexture => "depth_texture",
            Hint::TransmissionTexture => "transmission_texture",
            Hint::RefractionTexture => "refraction_texture",
            Hint::RefractionTextureAmount => "refraction_texture_amount",
            Hint::ScreenCoords => "screen_coords",
            Hint::FilterNearest => "filter_nearest",
            Hint::FilterLinear => "filter_linear",
            Hint::FilterMipmap => "filter_mipmap",
            Hint::FilterLinearMipmap => "filter_linear_mipmap",
            Hint::FilterAnisotropic => "filter_anisotropic",
            Hint::RepeatEnable => "repeat_enable",
            Hint::RepeatDisable => "repeat_disable",
            Hint::Unknown(s) => s.as_str(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct UniformDecl {
    pub name: String,
    pub ty: DataType,
    pub array_size: Option<usize>,
    pub hints: Vec<Hint>,
    pub default: Option<Expr>,
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct VaryingDecl {
    pub name: String,
    pub ty: DataType,
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct ConstDecl {
    pub name: String,
    pub ty: DataType,
    pub value: Expr,
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: DataType,
}

#[derive(Debug, Clone)]
pub struct FuncDecl {
    pub name: String,
    pub ret: Option<DataType>,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct ShaderAst {
    pub mode: ShaderMode,
    pub render_modes: Vec<(String, u32)>,
    pub uniforms: Vec<UniformDecl>,
    pub varyings: Vec<VaryingDecl>,
    pub consts: Vec<ConstDecl>,
    pub functions: Vec<FuncDecl>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
    LogicalAnd,
    LogicalOr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
    PreInc,
    PreDec,
    PostInc,
    PostDec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
}

impl AssignOp {
    pub fn to_bin(self) -> Option<BinOp> {
        let b = match self {
            AssignOp::Set => return None,
            AssignOp::Add => BinOp::Add,
            AssignOp::Sub => BinOp::Sub,
            AssignOp::Mul => BinOp::Mul,
            AssignOp::Div => BinOp::Div,
            AssignOp::Mod => BinOp::Mod,
            AssignOp::BitAnd => BinOp::BitAnd,
            AssignOp::BitOr => BinOp::BitOr,
            AssignOp::BitXor => BinOp::BitXor,
            AssignOp::ShiftLeft => BinOp::ShiftLeft,
            AssignOp::ShiftRight => BinOp::ShiftRight,
        };
        Some(b)
    }
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64, u32),
    Float(f64, u32),
    Bool(bool, u32),
    Ident(String, u32),
    Call {
        name: String,
        args: Vec<Expr>,
        line: u32,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
        line: u32,
    },
    Member {
        base: Box<Expr>,
        member: String,
        line: u32,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
        line: u32,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        line: u32,
    },
    Ternary {
        cond: Box<Expr>,
        then_value: Box<Expr>,
        else_value: Box<Expr>,
        line: u32,
    },
    Array(Vec<Expr>, u32),
}

impl Expr {
    pub fn line(&self) -> u32 {
        match self {
            Expr::Int(_, l)
            | Expr::Float(_, l)
            | Expr::Bool(_, l)
            | Expr::Ident(_, l)
            | Expr::Call { line: l, .. }
            | Expr::Index { line: l, .. }
            | Expr::Member { line: l, .. }
            | Expr::Unary { line: l, .. }
            | Expr::Binary { line: l, .. }
            | Expr::Ternary { line: l, .. }
            | Expr::Array(_, l) => *l,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Decl {
        ty: DataType,
        name: String,
        array_size: Option<Expr>,
        init: Option<Expr>,
        line: u32,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
        line: u32,
    },
    Expr(Expr, u32),
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
        line: u32,
    },
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Expr>,
        step: Option<Box<Stmt>>,
        body: Vec<Stmt>,
        line: u32,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
        line: u32,
    },
    Break(u32),
    Continue(u32),
    Return(Option<Expr>, u32),
    Discard(u32),
}
