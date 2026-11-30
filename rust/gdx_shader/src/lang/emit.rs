use std::collections::{BTreeSet, HashMap, HashSet};

use super::ast::*;
use super::builtins;
use super::lexer::ShaderError;
use super::types::{DataType, ScalarKind};
use crate::caps::ShaderCaps;

pub use gdx_core::shader::{
    GROUP_MATERIAL, GROUP_SCENE, GROUP_TEXTURES, RENDER_FLAG_BLEND_ADD, RENDER_FLAG_BLEND_DISABLED,
    RENDER_FLAG_BLEND_HL_ADD, RENDER_FLAG_BLEND_HL_MIX, RENDER_FLAG_BLEND_HL_SUB,
    RENDER_FLAG_BLEND_MUL, RENDER_FLAG_BLEND_PREMUL_ALPHA, RENDER_FLAG_BLEND_SUB,
    RENDER_FLAG_CULL_DISABLED, RENDER_FLAG_CULL_FRONT, RENDER_FLAG_DEPTH_DRAW_ALWAYS,
    RENDER_FLAG_DEPTH_DRAW_NEVER, RENDER_FLAG_DEPTH_DRAW_OPAQUE, RENDER_FLAG_DEPTH_TEST_DISABLED,
    RENDER_FLAG_SHADOWS_DISABLED, RENDER_FLAG_SKIP_FRAGMENT_TRANSFORM,
    RENDER_FLAG_SKIP_VERTEX_TRANSFORM, RENDER_FLAG_UNSHADED, RENDER_FLAG_VERTEX_LIGHTING,
    RENDER_FLAG_WORLD_SPACE_COORDS, RENDER_FLAG_WORLD_VERTEX_COORDS, TEX_FLAG_CANVAS_TEXTURE,
    TEX_FLAG_DEPTH_TEXTURE, TEX_FLAG_FILTER_ANISOTROPIC, TEX_FLAG_FILTER_LINEAR,
    TEX_FLAG_FILTER_LINEAR_MIPMAP, TEX_FLAG_FILTER_MIPMAP, TEX_FLAG_FILTER_NEAREST,
    TEX_FLAG_NORMAL_ROUGHNESS_TEXTURE, TEX_FLAG_REFRACTION_TEXTURE, TEX_FLAG_REPEAT_DISABLE,
    TEX_FLAG_REPEAT_ENABLE, TEX_FLAG_SCREEN_TEXTURE, TEX_FLAG_SOURCE_COLOR,
    TEX_FLAG_TRANSMISSION_TEXTURE,
};

#[derive(Debug, Clone)]
pub struct UniformMeta {
    pub name: String,
    pub ty: DataType,
    pub offset: u32,
    pub size: u32,
    pub array_size: u32,
    pub flags: u32,
}

#[derive(Debug, Clone)]
pub struct TextureMeta {
    pub name: String,
    pub ty: DataType,
    pub group: u32,
    pub binding: u32,
    pub sampler_binding: u32,
    pub flags: u32,
}

#[derive(Debug, Clone)]
pub struct Translation {
    pub wgsl: String,
    pub uniforms: Vec<UniformMeta>,
    pub textures: Vec<TextureMeta>,
    pub render_flags: u32,
    pub mode: ShaderMode,
    pub has_vertex: bool,
    pub has_fragment: bool,
    pub uniform_buffer_size: u32,
}

const WGSL_RESERVED: &[&str] = &[
    "alias",
    "break",
    "case",
    "const",
    "const_assert",
    "continue",
    "continuing",
    "default",
    "diagnostic",
    "discard",
    "else",
    "enable",
    "false",
    "fn",
    "for",
    "if",
    "let",
    "loop",
    "override",
    "requires",
    "return",
    "struct",
    "switch",
    "true",
    "var",
    "while",
    "NULL",
    "Self",
    "abstract",
    "active",
    "alignas",
    "alignof",
    "as",
    "asm",
    "asm_fragment",
    "async",
    "attribute",
    "auto",
    "await",
    "become",
    "binding_array",
    "cast",
    "catch",
    "class",
    "co_await",
    "co_return",
    "co_yield",
    "coherent",
    "column_major",
    "common",
    "compile",
    "compile_fragment",
    "concept",
    "const_cast",
    "consteval",
    "constexpr",
    "constinit",
    "crate",
    "debugger",
    "decltype",
    "delete",
    "demote",
    "demote_to_helper",
    "do",
    "dynamic_cast",
    "enum",
    "explicit",
    "export",
    "extends",
    "extern",
    "external",
    "fallthrough",
    "filter",
    "final",
    "finally",
    "friend",
    "from",
    "fxgroup",
    "get",
    "goto",
    "groupshared",
    "highp",
    "impl",
    "implements",
    "import",
    "inline",
    "instanceof",
    "interface",
    "layout",
    "lowp",
    "macro",
    "macro_rules",
    "match",
    "mediump",
    "meta",
    "mod",
    "module",
    "move",
    "mut",
    "mutable",
    "namespace",
    "new",
    "nil",
    "noexcept",
    "noinline",
    "nointerpolation",
    "non_coherent",
    "noncoherent",
    "noperspective",
    "null",
    "nullptr",
    "of",
    "operator",
    "package",
    "packoffset",
    "partition",
    "pass",
    "patch",
    "pixelfragment",
    "precise",
    "precision",
    "premerge",
    "priv",
    "protected",
    "pub",
    "public",
    "readonly",
    "ref",
    "regardless",
    "register",
    "reinterpret_cast",
    "require",
    "resource",
    "restrict",
    "self",
    "set",
    "shared",
    "sizeof",
    "smooth",
    "snorm",
    "static",
    "static_assert",
    "static_cast",
    "std",
    "subroutine",
    "super",
    "target",
    "template",
    "this",
    "thread_local",
    "throw",
    "trait",
    "try",
    "type",
    "typedef",
    "typeid",
    "typename",
    "union",
    "unless",
    "unorm",
    "unsafe",
    "unsized",
    "use",
    "using",
    "varying",
    "virtual",
    "volatile",
    "wgsl",
    "where",
    "with",
    "writeonly",
    "yield",
];

fn sanitize(name: &str) -> String {
    if WGSL_RESERVED.contains(&name) {
        format!("{name}_")
    } else {
        name.to_string()
    }
}

fn user_fn_name(name: &str, stage: Stage) -> String {
    let suffix = match stage {
        Stage::Vertex => "vs",
        Stage::Fragment => "fs",
        Stage::Light => "light",
        Stage::Compute => "cs",
    };
    format!("user_{}_{}", sanitize(name), suffix)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinKind {
    VertexInput,
    SceneGlobal,
    FragmentComputed,
    FragmentOutput,
    BuiltinTexture,
}

#[derive(Debug, Clone)]
struct BuiltinBinding {
    godot: String,
    wgsl: String,
    ty: DataType,
    kind: BuiltinKind,
    location: u32,
}

#[derive(Debug, Clone)]
struct VaryingPlan {
    godot: String,
    member: String,
    ty: DataType,
    flat: bool,
    user: bool,
}

struct Emitter<'a> {
    ast: &'a ShaderAst,
    caps: &'a ShaderCaps,
    out: String,
    indent: usize,
    scopes: Vec<Vec<(String, DataType)>>,
    funcs: HashMap<String, &'a FuncDecl>,
    varying_decls: HashMap<String, &'a VaryingDecl>,
    const_decls: HashMap<String, &'a ConstDecl>,
    value_uniforms: Vec<&'a UniformDecl>,
    texture_uniforms: Vec<&'a UniformDecl>,
    builtin_bindings: Vec<BuiltinBinding>,
    shared_varyings: Vec<VaryingPlan>,
    vertex_inputs: Vec<BuiltinBinding>,
    output_fields: Vec<(String, DataType)>,
    helpers: BTreeSet<&'static str>,
    stage: Stage,
    in_stage_entry: bool,
    nonuniform_depth: u32,
    needs_gradients: bool,
    has_gradients: bool,
    called: HashMap<String, HashSet<String>>,
    stage_funcs: HashMap<Stage, Option<&'a FuncDecl>>,
    temp_counter: u32,
}

pub fn translate(ast: &ShaderAst, caps: &ShaderCaps) -> Result<Translation, ShaderError> {
    let mut emitter = Emitter::new(ast, caps);
    emitter.run()
}

impl<'a> Emitter<'a> {
    fn new(ast: &'a ShaderAst, caps: &'a ShaderCaps) -> Self {
        let mut funcs = HashMap::new();
        for f in &ast.functions {
            funcs.insert(f.name.clone(), f);
        }
        let mut varying_decls = HashMap::new();
        for v in &ast.varyings {
            varying_decls.insert(v.name.clone(), v);
        }
        let mut const_decls = HashMap::new();
        for c in &ast.consts {
            const_decls.insert(c.name.clone(), c);
        }
        let mut value_uniforms = Vec::new();
        let mut texture_uniforms = Vec::new();
        for u in &ast.uniforms {
            if u.ty.is_sampler() {
                texture_uniforms.push(u);
            } else {
                value_uniforms.push(u);
            }
        }
        Self {
            ast,
            caps,
            out: String::new(),
            indent: 0,
            scopes: Vec::new(),
            funcs,
            varying_decls,
            const_decls,
            value_uniforms,
            texture_uniforms,
            builtin_bindings: Vec::new(),
            shared_varyings: Vec::new(),
            vertex_inputs: Vec::new(),
            output_fields: Vec::new(),
            helpers: BTreeSet::new(),
            stage: Stage::Vertex,
            in_stage_entry: false,
            nonuniform_depth: 0,
            needs_gradients: false,
            has_gradients: false,
            called: HashMap::new(),
            stage_funcs: HashMap::new(),
            temp_counter: 0,
        }
    }

    fn run(&mut self) -> Result<Translation, ShaderError> {
        let mode = self.ast.mode;
        match mode {
            ShaderMode::CanvasItem
            | ShaderMode::Spatial
            | ShaderMode::Sky
            | ShaderMode::Fog
            | ShaderMode::Particles => {}
        }

        self.stage_funcs
            .insert(Stage::Vertex, self.find_stage_func(Stage::Vertex));
        self.stage_funcs
            .insert(Stage::Fragment, self.find_stage_func(Stage::Fragment));
        if let Some(f) = self.find_stage_func(Stage::Light) {
            return Err(ShaderError::new(
                f.line,
                1,
                "light() functions are not supported by the wgpu backend",
            ));
        }

        self.build_builtin_plan(mode);
        self.compute_call_graph();

        let render_flags = self.parse_render_modes();
        let (uniforms, uniform_buffer_size) = self.layout_uniforms()?;
        let textures = self.layout_textures()?;

        self.emit_module(&uniforms, &textures)?;

        Ok(Translation {
            wgsl: self.out.clone(),
            uniforms,
            textures,
            render_flags,
            mode,
            has_vertex: true,
            has_fragment: true,
            uniform_buffer_size,
        })
    }

    fn find_stage_func(&self, stage: Stage) -> Option<&'a FuncDecl> {
        let name = stage.name();
        self.ast
            .functions
            .iter()
            .find(|f| f.name == name && f.params.is_empty())
    }

    fn build_builtin_plan(&mut self, mode: ShaderMode) {
        match mode {
            ShaderMode::CanvasItem => {
                self.vertex_inputs = vec![
                    BuiltinBinding {
                        godot: "VERTEX".into(),
                        wgsl: "vertex".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::VertexInput,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "COLOR".into(),
                        wgsl: "color".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::VertexInput,
                        location: 1,
                    },
                    BuiltinBinding {
                        godot: "UV".into(),
                        wgsl: "uv".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::VertexInput,
                        location: 2,
                    },
                ];
                self.shared_varyings = vec![
                    VaryingPlan {
                        godot: "UV".into(),
                        member: "uv".into(),
                        ty: DataType::Vec2,
                        flat: false,
                        user: false,
                    },
                    VaryingPlan {
                        godot: "gd_vertex_color".into(),
                        member: "v_color".into(),
                        ty: DataType::Vec4,
                        flat: false,
                        user: false,
                    },
                ];
                self.builtin_bindings = vec![
                    BuiltinBinding {
                        godot: "TIME".into(),
                        wgsl: "time".into(),
                        ty: DataType::Float,
                        kind: BuiltinKind::SceneGlobal,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "FRAGCOORD".into(),
                        wgsl: "position".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::FragmentComputed,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "SCREEN_UV".into(),
                        wgsl: "screen_uv".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::FragmentComputed,
                        location: 1,
                    },
                    BuiltinBinding {
                        godot: "SCREEN_PIXEL_SIZE".into(),
                        wgsl: "screen_pixel_size".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::FragmentComputed,
                        location: 2,
                    },
                    BuiltinBinding {
                        godot: "POINT_COORD".into(),
                        wgsl: "point_coord".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::FragmentComputed,
                        location: 3,
                    },
                    BuiltinBinding {
                        godot: "TEXTURE".into(),
                        wgsl: "canvas_texture".into(),
                        ty: DataType::Sampler2D,
                        kind: BuiltinKind::BuiltinTexture,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "COLOR".into(),
                        wgsl: "color".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::FragmentOutput,
                        location: 0,
                    },
                ];
                self.output_fields = vec![("color".into(), DataType::Vec4)];
            }
            ShaderMode::Spatial => {
                self.vertex_inputs = vec![
                    BuiltinBinding {
                        godot: "VERTEX".into(),
                        wgsl: "vertex".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::VertexInput,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "NORMAL".into(),
                        wgsl: "normal".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::VertexInput,
                        location: 1,
                    },
                    BuiltinBinding {
                        godot: "TANGENT".into(),
                        wgsl: "tangent".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::VertexInput,
                        location: 2,
                    },
                    BuiltinBinding {
                        godot: "BINORMAL".into(),
                        wgsl: "binormal".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::VertexInput,
                        location: 3,
                    },
                    BuiltinBinding {
                        godot: "UV".into(),
                        wgsl: "uv".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::VertexInput,
                        location: 4,
                    },
                    BuiltinBinding {
                        godot: "UV2".into(),
                        wgsl: "uv2".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::VertexInput,
                        location: 5,
                    },
                    BuiltinBinding {
                        godot: "COLOR".into(),
                        wgsl: "color".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::VertexInput,
                        location: 6,
                    },
                ];
                self.shared_varyings = vec![
                    VaryingPlan {
                        godot: "UV".into(),
                        member: "uv".into(),
                        ty: DataType::Vec2,
                        flat: false,
                        user: false,
                    },
                    VaryingPlan {
                        godot: "UV2".into(),
                        member: "uv2".into(),
                        ty: DataType::Vec2,
                        flat: false,
                        user: false,
                    },
                    VaryingPlan {
                        godot: "COLOR".into(),
                        member: "color".into(),
                        ty: DataType::Vec4,
                        flat: false,
                        user: false,
                    },
                    VaryingPlan {
                        godot: "gd_world_pos".into(),
                        member: "world_pos".into(),
                        ty: DataType::Vec3,
                        flat: false,
                        user: false,
                    },
                ];
                self.builtin_bindings = vec![
                    BuiltinBinding {
                        godot: "MODEL_MATRIX".into(),
                        wgsl: "model".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "INV_MODEL_MATRIX".into(),
                        wgsl: "inv_model".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 1,
                    },
                    BuiltinBinding {
                        godot: "MODELVIEW_MATRIX".into(),
                        wgsl: "modelview".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 2,
                    },
                    BuiltinBinding {
                        godot: "INV_MODELVIEW_MATRIX".into(),
                        wgsl: "inv_modelview".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 3,
                    },
                    BuiltinBinding {
                        godot: "PROJECTION_MATRIX".into(),
                        wgsl: "projection".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 4,
                    },
                    BuiltinBinding {
                        godot: "INV_PROJECTION_MATRIX".into(),
                        wgsl: "inv_projection".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 5,
                    },
                    BuiltinBinding {
                        godot: "VIEW_MATRIX".into(),
                        wgsl: "view_matrix".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 6,
                    },
                    BuiltinBinding {
                        godot: "INV_VIEW_MATRIX".into(),
                        wgsl: "inv_view".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 7,
                    },
                    BuiltinBinding {
                        godot: "MODEL_NORMAL_MATRIX".into(),
                        wgsl: "model_normal".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 8,
                    },
                    BuiltinBinding {
                        godot: "CAMERA_POSITION_WORLD".into(),
                        wgsl: "camera_position".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::SceneGlobal,
                        location: 9,
                    },
                    BuiltinBinding {
                        godot: "INSTANCE_ID".into(),
                        wgsl: "instance_id".into(),
                        ty: DataType::Int,
                        kind: BuiltinKind::SceneGlobal,
                        location: 10,
                    },
                    BuiltinBinding {
                        godot: "INSTANCE_CUSTOM".into(),
                        wgsl: "instance_custom".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 11,
                    },
                    BuiltinBinding {
                        godot: "INSTANCE_TRANSFORM".into(),
                        wgsl: "instance_transform".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 12,
                    },
                    BuiltinBinding {
                        godot: "TIME".into(),
                        wgsl: "time".into(),
                        ty: DataType::Float,
                        kind: BuiltinKind::SceneGlobal,
                        location: 13,
                    },
                    BuiltinBinding {
                        godot: "FRAGCOORD".into(),
                        wgsl: "position".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::FragmentComputed,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "SCREEN_UV".into(),
                        wgsl: "screen_uv".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::FragmentComputed,
                        location: 1,
                    },
                    BuiltinBinding {
                        godot: "VIEW".into(),
                        wgsl: "view_pos".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::FragmentComputed,
                        location: 2,
                    },
                    BuiltinBinding {
                        godot: "ALBEDO".into(),
                        wgsl: "albedo".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::FragmentOutput,
                        location: 0,
                    },
                ];
                self.output_fields = vec![("albedo".into(), DataType::Vec4)];
            }
            ShaderMode::Sky => {
                self.output_fields = vec![("eye_dir".into(), DataType::Vec3)];
                self.builtin_bindings = vec![
                    BuiltinBinding {
                        godot: "TIME".into(),
                        wgsl: "time".into(),
                        ty: DataType::Float,
                        kind: BuiltinKind::SceneGlobal,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "EYEDIR".into(),
                        wgsl: "eye_dir".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::FragmentOutput,
                        location: 0,
                    },
                ];
            }
            ShaderMode::Fog => {
                self.output_fields = vec![("color".into(), DataType::Vec4)];
                self.builtin_bindings = vec![BuiltinBinding {
                    godot: "FRAGCOORD".into(),
                    wgsl: "position".into(),
                    ty: DataType::Vec2,
                    kind: BuiltinKind::FragmentComputed,
                    location: 0,
                }];
            }
            ShaderMode::Particles => {
                self.vertex_inputs = vec![
                    BuiltinBinding {
                        godot: "VERTEX".into(),
                        wgsl: "vertex".into(),
                        ty: DataType::Vec3,
                        kind: BuiltinKind::VertexInput,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "COLOR".into(),
                        wgsl: "color".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::VertexInput,
                        location: 1,
                    },
                    BuiltinBinding {
                        godot: "UV".into(),
                        wgsl: "uv".into(),
                        ty: DataType::Vec2,
                        kind: BuiltinKind::VertexInput,
                        location: 2,
                    },
                    BuiltinBinding {
                        godot: "CUSTOM".into(),
                        wgsl: "custom".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::VertexInput,
                        location: 3,
                    },
                ];
                self.shared_varyings = vec![
                    VaryingPlan {
                        godot: "UV".into(),
                        member: "uv".into(),
                        ty: DataType::Vec2,
                        flat: false,
                        user: false,
                    },
                    VaryingPlan {
                        godot: "COLOR".into(),
                        member: "color".into(),
                        ty: DataType::Vec4,
                        flat: false,
                        user: false,
                    },
                ];
                self.builtin_bindings = vec![
                    BuiltinBinding {
                        godot: "COLOR".into(),
                        wgsl: "color".into(),
                        ty: DataType::Vec4,
                        kind: BuiltinKind::FragmentOutput,
                        location: 0,
                    },
                    BuiltinBinding {
                        godot: "PARTICLE_TRANSFORM".into(),
                        wgsl: "instance_transform".into(),
                        ty: DataType::Mat4,
                        kind: BuiltinKind::SceneGlobal,
                        location: 0,
                    },
                ];
                self.output_fields = vec![("color".into(), DataType::Vec4)];
            }
        }

        for v in &self.ast.varyings {
            self.shared_varyings.push(VaryingPlan {
                godot: v.name.clone(),
                member: format!("v_{}", sanitize(&v.name)),
                ty: v.ty,
                flat: !matches!(
                    v.ty,
                    DataType::Float | DataType::Vec2 | DataType::Vec3 | DataType::Vec4
                ),
                user: true,
            });
        }
    }

    fn compute_call_graph(&mut self) {
        for stage in [Stage::Vertex, Stage::Fragment] {
            let mut called = HashSet::new();
            if let Some(f) = self.stage_funcs.get(&stage).and_then(|f| *f) {
                self.collect_calls(&f.body, &mut called);
            }
            self.called.insert(stage.name().to_string(), called);
        }
    }

    fn collect_calls(&self, stmts: &[Stmt], out: &mut HashSet<String>) {
        for s in stmts {
            self.collect_calls_stmt(s, out);
        }
    }

    fn collect_calls_stmt(&self, s: &Stmt, out: &mut HashSet<String>) {
        match s {
            Stmt::Decl { init, .. } => {
                if let Some(e) = init {
                    self.collect_calls_expr(e, out);
                }
            }
            Stmt::Assign { target, value, .. } => {
                self.collect_calls_expr(target, out);
                self.collect_calls_expr(value, out);
            }
            Stmt::Expr(e, _) => self.collect_calls_expr(e, out),
            Stmt::If {
                cond,
                then_body,
                else_body,
                ..
            } => {
                self.collect_calls_expr(cond, out);
                self.collect_calls(then_body, out);
                if let Some(b) = else_body {
                    self.collect_calls(b, out);
                }
            }
            Stmt::For {
                init,
                cond,
                step,
                body,
                ..
            } => {
                if let Some(i) = init {
                    self.collect_calls_stmt(i, out);
                }
                if let Some(c) = cond {
                    self.collect_calls_expr(c, out);
                }
                if let Some(s) = step {
                    self.collect_calls_stmt(s, out);
                }
                self.collect_calls(body, out);
            }
            Stmt::While { cond, body, .. } => {
                self.collect_calls_expr(cond, out);
                self.collect_calls(body, out);
            }
            Stmt::Return(Some(e), _) => self.collect_calls_expr(e, out),
            Stmt::Return(None, _) | Stmt::Break(_) | Stmt::Continue(_) | Stmt::Discard(_) => {}
        }
    }

    fn collect_calls_expr(&self, e: &Expr, out: &mut HashSet<String>) {
        match e {
            Expr::Call { name, args, .. } => {
                if self.funcs.contains_key(name) {
                    out.insert(name.clone());
                }
                for a in args {
                    self.collect_calls_expr(a, out);
                }
            }
            Expr::Index { base, index, .. } => {
                self.collect_calls_expr(base, out);
                self.collect_calls_expr(index, out);
            }
            Expr::Member { base, .. } => self.collect_calls_expr(base, out),
            Expr::Unary { expr, .. } => self.collect_calls_expr(expr, out),
            Expr::Binary { lhs, rhs, .. } => {
                self.collect_calls_expr(lhs, out);
                self.collect_calls_expr(rhs, out);
            }
            Expr::Ternary {
                cond,
                then_value,
                else_value,
                ..
            } => {
                self.collect_calls_expr(cond, out);
                self.collect_calls_expr(then_value, out);
                self.collect_calls_expr(else_value, out);
            }
            Expr::Array(items, _) => {
                for i in items {
                    self.collect_calls_expr(i, out);
                }
            }
            Expr::Int(_, _) | Expr::Float(_, _) | Expr::Bool(_, _) | Expr::Ident(_, _) => {}
        }
    }

    fn parse_render_modes(&self) -> u32 {
        let mut flags = 0u32;
        for (name, _) in &self.ast.render_modes {
            match name.as_str() {
                "blend_add" => flags |= RENDER_FLAG_BLEND_ADD,
                "blend_sub" => flags |= RENDER_FLAG_BLEND_SUB,
                "blend_mul" => flags |= RENDER_FLAG_BLEND_MUL,
                "blend_premul_alpha" => flags |= RENDER_FLAG_BLEND_PREMUL_ALPHA,
                "blend_disabled" => flags |= RENDER_FLAG_BLEND_DISABLED,
                "blend_hl_mix" => flags |= RENDER_FLAG_BLEND_HL_MIX,
                "blend_hl_add" => flags |= RENDER_FLAG_BLEND_HL_ADD,
                "blend_hl_sub" => flags |= RENDER_FLAG_BLEND_HL_SUB,
                "unshaded" => flags |= RENDER_FLAG_UNSHADED,
                "vertex_lighting" => flags |= RENDER_FLAG_VERTEX_LIGHTING,
                "depth_test_disabled" => flags |= RENDER_FLAG_DEPTH_TEST_DISABLED,
                "depth_draw_always" => flags |= RENDER_FLAG_DEPTH_DRAW_ALWAYS,
                "depth_draw_never" => flags |= RENDER_FLAG_DEPTH_DRAW_NEVER,
                "depth_draw_opaque" => flags |= RENDER_FLAG_DEPTH_DRAW_OPAQUE,
                "cull_front" => flags |= RENDER_FLAG_CULL_FRONT,
                "cull_disabled" => flags |= RENDER_FLAG_CULL_DISABLED,
                "skip_vertex_transform" => flags |= RENDER_FLAG_SKIP_VERTEX_TRANSFORM,
                "world_vertex_coords" => flags |= RENDER_FLAG_WORLD_VERTEX_COORDS,
                "world_space_coords" => flags |= RENDER_FLAG_WORLD_SPACE_COORDS,
                "skip_fragment_transform" => flags |= RENDER_FLAG_SKIP_FRAGMENT_TRANSFORM,
                "shadows_disabled" => flags |= RENDER_FLAG_SHADOWS_DISABLED,
                _ => {}
            }
        }
        flags
    }

    fn layout_uniforms(&self) -> Result<(Vec<UniformMeta>, u32), ShaderError> {
        let mut metas = Vec::new();
        let mut offset = 0u32;
        for u in &self.value_uniforms {
            let base_align = u.ty.uniform_align();
            let elem_size = u.ty.uniform_size();
            let count = u.array_size.unwrap_or(1).max(1) as u32;
            let stride = align_up(elem_size, base_align);
            offset = align_up(offset, base_align);
            let total = stride * count;
            metas.push(UniformMeta {
                name: u.name.clone(),
                ty: u.ty,
                offset,
                size: total,
                array_size: count,
                flags: uniform_hint_flags(u),
            });
            offset += total;
        }
        let size = align_up(offset, 16);
        if size > self.caps.max_uniform_buffer_binding_size {
            return Err(ShaderError::new(
                1,
                1,
                format!(
                    "uniform buffer requires {size} bytes, device limit is {}",
                    self.caps.max_uniform_buffer_binding_size
                ),
            ));
        }
        Ok((metas, size))
    }

    fn layout_textures(&self) -> Result<Vec<TextureMeta>, ShaderError> {
        let mut metas = Vec::new();
        let mut binding = 0u32;
        let mut needs_canvas_texture = self.ast.mode == ShaderMode::CanvasItem;
        for u in &self.texture_uniforms {
            if u.hints.iter().any(builtins::hint_is_texture_source) {
                needs_canvas_texture = false;
            }
        }
        if needs_canvas_texture {
            metas.push(TextureMeta {
                name: "canvas_texture".into(),
                ty: DataType::Sampler2D,
                group: GROUP_TEXTURES,
                binding,
                sampler_binding: binding + 1,
                flags: TEX_FLAG_CANVAS_TEXTURE,
            });
            binding += 2;
        }
        for u in &self.texture_uniforms {
            metas.push(TextureMeta {
                name: u.name.clone(),
                ty: u.ty,
                group: GROUP_TEXTURES,
                binding,
                sampler_binding: binding + 1,
                flags: texture_hint_flags(u),
            });
            binding += 2;
        }
        let sampler_count = metas.len() as u32;
        if sampler_count > self.caps.max_samplers_per_shader_stage {
            return Err(ShaderError::new(
                1,
                1,
                format!(
                    "shader needs {sampler_count} samplers, device limit is {}",
                    self.caps.max_samplers_per_shader_stage
                ),
            ));
        }
        if self.caps.max_bind_groups < GROUP_TEXTURES + 1 {
            return Err(ShaderError::new(
                1,
                1,
                format!(
                    "shader needs {} bind groups, device limit is {}",
                    GROUP_TEXTURES + 1,
                    self.caps.max_bind_groups
                ),
            ));
        }
        Ok(metas)
    }

    fn emit_module(
        &mut self,
        uniforms: &[UniformMeta],
        textures: &[TextureMeta],
    ) -> Result<(), ShaderError> {
        self.emit_scene_struct();
        self.line("@group(0) @binding(0) var<uniform> scene: SceneUniforms;");
        self.line("");

        if !uniforms.is_empty() {
            self.line("struct MaterialUniforms {");
            self.indent += 1;
            for m in uniforms {
                let ty = uniform_wgsl_type(m.ty);
                if m.array_size > 1 {
                    self.line(&format!(
                        "{}: array<{}, {}>,",
                        sanitize(&m.name),
                        ty,
                        m.array_size
                    ));
                } else {
                    self.line(&format!("{}: {},", sanitize(&m.name), ty));
                }
            }
            self.indent -= 1;
            self.line("}");
            self.line("@group(1) @binding(0) var<uniform> material: MaterialUniforms;");
            self.line("");
        }

        for t in textures {
            let ty = t.ty.wgsl_type();
            self.line(&format!(
                "@group({}) @binding({}) var {}: {};",
                t.group,
                t.binding,
                sanitize(&t.name),
                ty
            ));
            self.line(&format!(
                "@group({}) @binding({}) var {}_sampler: sampler;",
                t.group,
                t.sampler_binding,
                sanitize(&t.name)
            ));
        }
        if !textures.is_empty() {
            self.line("");
        }

        for c in &self.ast.consts {
            let value = self.emit_expr(&c.value)?;
            self.line(&format!(
                "const {}: {} = {};",
                sanitize(&c.name),
                c.ty.wgsl_type(),
                value.0
            ));
        }
        if !self.ast.consts.is_empty() {
            self.line("");
        }

        self.emit_user_functions(Stage::Vertex)?;
        self.emit_user_functions(Stage::Fragment)?;

        self.emit_vertex_stage()?;
        self.emit_fragment_stage()?;

        self.emit_helpers();

        Ok(())
    }

    fn emit_scene_struct(&mut self) {
        self.line("struct SceneUniforms {");
        self.indent += 1;
        self.line("view: mat4x4<f32>,");
        self.line("projection: mat4x4<f32>,");
        self.line("model: mat4x4<f32>,");
        self.line("inv_model: mat4x4<f32>,");
        self.line("modelview: mat4x4<f32>,");
        self.line("inv_modelview: mat4x4<f32>,");
        self.line("view_matrix: mat4x4<f32>,");
        self.line("inv_view: mat4x4<f32>,");
        self.line("model_normal: mat4x4<f32>,");
        self.line("camera_position: vec4<f32>,");
        self.line("instance_transform: mat4x4<f32>,");
        self.line("instance_custom: vec4<f32>,");
        self.line("canvas_transform: mat4x4<f32>,");
        self.line("screen_size: vec4<f32>,");
        self.line("instance_id: i32,");
        self.line("time: f32,");
        self.indent -= 1;
        self.line("}");
    }

    fn emit_user_functions(&mut self, stage: Stage) -> Result<(), ShaderError> {
        let called = match self.called.get(stage.name()) {
            Some(c) => c.clone(),
            None => return Ok(()),
        };
        let mut names: Vec<String> = called
            .iter()
            .filter(|n| !matches!(n.as_str(), "vertex" | "fragment" | "light" | "compute"))
            .cloned()
            .collect();
        names.sort();
        for name in names {
            let f = match self.funcs.get(&name) {
                Some(f) => *f,
                None => continue,
            };
            self.emit_user_function(f, stage)?;
        }
        Ok(())
    }

    fn emit_user_function(&mut self, f: &'a FuncDecl, stage: Stage) -> Result<(), ShaderError> {
        let saved_stage = self.stage;
        let saved_entry = self.in_stage_entry;
        let saved_scopes = std::mem::take(&mut self.scopes);
        self.stage = stage;
        self.in_stage_entry = false;
        self.scopes.push(Vec::new());

        let mut params = Vec::new();
        for p in &f.params {
            params.push(format!("{}: {}", sanitize(&p.name), p.ty.wgsl_type()));
            self.declare_local(&p.name, p.ty);
        }
        let ret = match f.ret {
            Some(t) => format!(" -> {}", t.wgsl_type()),
            None => String::new(),
        };
        self.line(&format!(
            "fn {}({}){} {{",
            user_fn_name(&f.name, stage),
            params.join(", "),
            ret
        ));
        self.indent += 1;
        for stmt in &f.body {
            self.emit_stmt(stmt)?;
        }
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.scopes = saved_scopes;
        self.stage = saved_stage;
        self.in_stage_entry = saved_entry;
        Ok(())
    }

    fn emit_vertex_stage(&mut self) -> Result<(), ShaderError> {
        let mode = self.ast.mode;
        let stage_func = self.stage_funcs.get(&Stage::Vertex).and_then(|f| *f);

        self.line("struct VertexOutput {");
        self.indent += 1;
        self.line("@builtin(position) position: vec4<f32>,");
        for (loc, v) in self.shared_varyings.clone().iter().enumerate() {
            let interp = if v.flat { "@interpolate(flat) " } else { "" };
            self.line(&format!(
                "@location({}) {}{}: {},",
                loc,
                interp,
                v.member,
                v.ty.wgsl_type()
            ));
        }
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line("struct VertexState {");
        self.indent += 1;
        self.line("position: vec4<f32>,");
        for v in self.shared_varyings.clone() {
            self.line(&format!("{}: {},", v.member, v.ty.wgsl_type()));
        }
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line("fn gd_vs_finish(state: VertexState) -> VertexOutput {");
        self.indent += 1;
        self.line("var out: VertexOutput;");
        self.line("out.position = state.position;");
        for v in self.shared_varyings.clone() {
            self.line(&format!("out.{} = state.{};", v.member, v.member));
        }
        self.line("return out;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line("@vertex");
        let params: Vec<String> = self
            .vertex_inputs
            .clone()
            .iter()
            .map(|v| format!("@location({}) {}: {}", v.location, v.wgsl, v.ty.wgsl_type()))
            .collect();
        self.line(&format!(
            "fn vs_main({}) -> VertexOutput {{",
            params.join(", ")
        ));
        self.indent += 1;
        self.scopes.push(Vec::new());

        self.line("var state: VertexState;");
        if mode == ShaderMode::CanvasItem {
            self.line("let point_size: f32 = 1.0;");
        }
        match mode {
            ShaderMode::CanvasItem => {
                self.line("state.position = scene.canvas_transform * vec4<f32>(vertex, 0.0, 1.0);");
            }
            ShaderMode::Spatial => {
                self.line(
                    "state.position = scene.projection * scene.view_matrix * scene.model * vec4<f32>(vertex, 1.0);",
                );
            }
            ShaderMode::Particles => {
                self.line(
                    "state.position = scene.projection * scene.view_matrix * scene.instance_transform * vec4<f32>(vertex, 1.0);",
                );
            }
            _ => {
                self.line("state.position = vec4<f32>(vertex, 0.0, 1.0);");
            }
        }
        for v in self.shared_varyings.clone() {
            let init = match (mode, v.member.as_str()) {
                (ShaderMode::CanvasItem, "uv") => "uv".to_string(),
                (ShaderMode::CanvasItem, "v_color") => "color".to_string(),
                (ShaderMode::Spatial, "uv") => "uv".to_string(),
                (ShaderMode::Spatial, "uv2") => "uv2".to_string(),
                (ShaderMode::Spatial, "color") => "color".to_string(),
                (ShaderMode::Spatial, "world_pos") => {
                    "(scene.model * vec4<f32>(vertex, 1.0)).xyz".to_string()
                }
                (ShaderMode::Particles, "uv") => "uv".to_string(),
                (ShaderMode::Particles, "color") => "color".to_string(),
                _ => default_value(&v.ty),
            };
            self.line(&format!("state.{} = {};", v.member, init));
        }

        self.stage = Stage::Vertex;
        self.in_stage_entry = true;
        if let Some(f) = stage_func {
            self.scopes.push(Vec::new());
            for stmt in &f.body {
                self.emit_stmt(stmt)?;
            }
            self.scopes.pop();
        }

        self.line("return gd_vs_finish(state);");
        self.indent -= 1;
        self.line("}");
        self.line("");
        self.in_stage_entry = false;
        self.scopes.pop();
        Ok(())
    }

    fn emit_fragment_stage(&mut self) -> Result<(), ShaderError> {
        let mode = self.ast.mode;
        let stage_func = self.stage_funcs.get(&Stage::Fragment).and_then(|f| *f);

        self.line("struct FragmentInput {");
        self.indent += 1;
        self.line("@builtin(position) position: vec4<f32>,");
        for (loc, v) in self.shared_varyings.clone().iter().enumerate() {
            let interp = if v.flat { "@interpolate(flat) " } else { "" };
            self.line(&format!(
                "@location({}) {}{}: {},",
                loc,
                interp,
                v.member,
                v.ty.wgsl_type()
            ));
        }
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line("struct FragmentOutput {");
        self.indent += 1;
        for (loc, (name, ty)) in self.output_fields.clone().into_iter().enumerate() {
            self.line(&format!("@location({}) {}: {},", loc, name, ty.wgsl_type()));
        }
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line("struct FragmentState {");
        self.indent += 1;
        for (name, ty) in self.output_fields.clone() {
            self.line(&format!("{}: {},", name, ty.wgsl_type()));
        }
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line("fn gd_fs_finish(state: FragmentState) -> FragmentOutput {");
        self.indent += 1;
        self.line("var out: FragmentOutput;");
        for (name, _) in self.output_fields.clone() {
            self.line(&format!("out.{} = state.{};", name, name));
        }
        self.line("return out;");
        self.indent -= 1;
        self.line("}");
        self.line("");

        self.line("@fragment");
        self.line("fn fs_main(input: FragmentInput) -> FragmentOutput {");
        self.indent += 1;
        self.scopes.push(Vec::new());

        self.line("var state: FragmentState;");
        for (name, ty) in self.output_fields.clone() {
            let init = match (mode, name.as_str()) {
                (ShaderMode::CanvasItem, "color") => {
                    "textureSample(canvas_texture, canvas_texture_sampler, input.uv) * input.v_color"
                        .to_string()
                }
                (ShaderMode::Spatial, "albedo") => "input.color".to_string(),
                _ => default_value(&ty),
            };
            self.line(&format!("state.{} = {};", name, init));
        }

        let needs_screen = self.stage_uses_builtin(Stage::Fragment, "SCREEN_UV")
            || self.stage_uses_builtin(Stage::Fragment, "SCREEN_PIXEL_SIZE");
        if needs_screen {
            self.line("let screen_uv = input.position.xy / scene.screen_size.xy;");
            self.line("let screen_pixel_size = vec2<f32>(1.0) / scene.screen_size.xy;");
        }
        if self.stage_uses_builtin(Stage::Fragment, "POINT_COORD") {
            self.line("let point_coord = fract(input.position.xy);");
        }
        if self.stage_uses_builtin(Stage::Fragment, "VIEW") {
            self.line("let view_pos = (scene.view_matrix * vec4<f32>(input.world_pos, 1.0)).xyz;");
        }
        if self.needs_gradients && self.stage_uses_texture(Stage::Fragment) {
            self.line("let gd_grad_dx = dpdx(input.uv);");
            self.line("let gd_grad_dy = dpdy(input.uv);");
            self.has_gradients = true;
        }

        self.stage = Stage::Fragment;
        self.in_stage_entry = true;
        if let Some(f) = stage_func {
            self.scopes.push(Vec::new());
            for stmt in &f.body {
                self.emit_stmt(stmt)?;
            }
            self.scopes.pop();
        }

        self.line("return gd_fs_finish(state);");
        self.indent -= 1;
        self.line("}");
        self.line("");
        self.in_stage_entry = false;
        self.scopes.pop();
        Ok(())
    }

    fn stage_uses_builtin(&self, stage: Stage, name: &str) -> bool {
        let idents = self.identifiers_for_stage(stage);
        idents.contains(name)
    }

    fn stage_uses_texture(&self, stage: Stage) -> bool {
        let idents = self.identifiers_for_stage(stage);
        self.texture_uniforms
            .iter()
            .any(|u| idents.contains(&u.name))
            || (self.ast.mode == ShaderMode::CanvasItem && idents.contains("TEXTURE"))
    }

    fn identifiers_for_stage(&self, stage: Stage) -> HashSet<String> {
        let mut out = HashSet::new();
        if let Some(f) = self.stage_funcs.get(&stage).and_then(|f| *f) {
            self.collect_idents(&f.body, &mut out);
        }
        let called = self.called.get(stage.name()).cloned().unwrap_or_default();
        for name in called {
            if let Some(f) = self.funcs.get(&name) {
                self.collect_idents(&f.body, &mut out);
            }
        }
        out
    }

    fn collect_idents(&self, stmts: &[Stmt], out: &mut HashSet<String>) {
        for s in stmts {
            match s {
                Stmt::Decl { init: Some(e), .. } => self.collect_idents_expr(e, out),
                Stmt::Decl { init: None, .. } => {}
                Stmt::Assign { target, value, .. } => {
                    self.collect_idents_expr(target, out);
                    self.collect_idents_expr(value, out);
                }
                Stmt::Expr(e, _) => self.collect_idents_expr(e, out),
                Stmt::If {
                    cond,
                    then_body,
                    else_body,
                    ..
                } => {
                    self.collect_idents_expr(cond, out);
                    self.collect_idents(then_body, out);
                    if let Some(b) = else_body {
                        self.collect_idents(b, out);
                    }
                }
                Stmt::For {
                    init,
                    cond,
                    step,
                    body,
                    ..
                } => {
                    if let Some(i) = init {
                        self.collect_idents_stmt(i, out);
                    }
                    if let Some(c) = cond {
                        self.collect_idents_expr(c, out);
                    }
                    if let Some(s) = step {
                        self.collect_idents_stmt(s, out);
                    }
                    self.collect_idents(body, out);
                }
                Stmt::While { cond, body, .. } => {
                    self.collect_idents_expr(cond, out);
                    self.collect_idents(body, out);
                }
                Stmt::Return(Some(e), _) => self.collect_idents_expr(e, out),
                _ => {}
            }
        }
    }

    fn collect_idents_stmt(&self, s: &Stmt, out: &mut HashSet<String>) {
        self.collect_idents(std::slice::from_ref(s), out);
    }

    fn collect_idents_expr(&self, e: &Expr, out: &mut HashSet<String>) {
        match e {
            Expr::Ident(name, _) => {
                out.insert(name.clone());
            }
            Expr::Call { args, .. } => {
                for a in args {
                    self.collect_idents_expr(a, out);
                }
            }
            Expr::Index { base, index, .. } => {
                self.collect_idents_expr(base, out);
                self.collect_idents_expr(index, out);
            }
            Expr::Unary { expr, .. } => self.collect_idents_expr(expr, out),
            Expr::Binary { lhs, rhs, .. } => {
                self.collect_idents_expr(lhs, out);
                self.collect_idents_expr(rhs, out);
            }
            Expr::Ternary {
                cond,
                then_value,
                else_value,
                ..
            } => {
                self.collect_idents_expr(cond, out);
                self.collect_idents_expr(then_value, out);
                self.collect_idents_expr(else_value, out);
            }
            Expr::Array(items, _) => {
                for i in items {
                    self.collect_idents_expr(i, out);
                }
            }
            _ => {}
        }
    }

    fn emit_helpers(&mut self) {
        let helpers: Vec<&'static str> = self.helpers.iter().copied().collect();
        for h in helpers {
            match h {
                "mod" => {
                    self.line("fn gd_mod(a: f32, b: f32) -> f32 {");
                    self.line("    return a - b * floor(a / b);");
                    self.line("}");
                    self.line("");
                }
                "is_equal_approx" => {
                    self.line("fn gd_is_equal_approx(a: f32, b: f32) -> bool {");
                    self.line("    return abs(a - b) < 0.00001;");
                    self.line("}");
                    self.line("");
                }
                "is_zero_approx" => {
                    self.line("fn gd_is_zero_approx(a: f32) -> bool {");
                    self.line("    return abs(a) < 0.00001;");
                    self.line("}");
                    self.line("");
                }
                "rgb2hsv" => {
                    self.line("fn gd_rgb2hsv(rgb: vec3<f32>) -> vec3<f32> {");
                    self.line("    let c = max(rgb, vec3<f32>(0.0));");
                    self.line("    let d = min(c, vec3<f32>(1.0));");
                    self.line("    let max_c = max(c.x, max(c.y, c.z));");
                    self.line("    let min_c = min(d.x, min(d.y, d.z));");
                    self.line("    let delta = max_c - min_c;");
                    self.line("    var h = 0.0;");
                    self.line("    if (delta > 0.0) {");
                    self.line("        if (max_c == c.x) {");
                    self.line("            h = (c.y - c.z) / delta;");
                    self.line("        } else if (max_c == c.y) {");
                    self.line("            h = 2.0 + (c.z - c.x) / delta;");
                    self.line("        } else {");
                    self.line("            h = 4.0 + (c.x - c.y) / delta;");
                    self.line("        }");
                    self.line("        h = h / 6.0;");
                    self.line("        if (h < 0.0) { h = h + 1.0; }");
                    self.line("    }");
                    self.line("    let s = select(0.0, delta / max_c, max_c > 0.0);");
                    self.line("    return vec3<f32>(h, s, max_c);");
                    self.line("}");
                    self.line("");
                }
                "hsv2rgb" => {
                    self.line("fn gd_hsv2rgb(hsv: vec3<f32>) -> vec3<f32> {");
                    self.line("    let h = fract(hsv.x) * 6.0;");
                    self.line("    let s = clamp(hsv.y, 0.0, 1.0);");
                    self.line("    let v = hsv.z;");
                    self.line("    let i = floor(h);");
                    self.line("    let f = h - i;");
                    self.line("    let p = v * (1.0 - s);");
                    self.line("    let q = v * (1.0 - s * f);");
                    self.line("    let t = v * (1.0 - s * (1.0 - f));");
                    self.line("    var rgb = vec3<f32>(0.0);");
                    self.line("    if (i < 1.0) { rgb = vec3<f32>(v, t, p); }");
                    self.line("    else if (i < 2.0) { rgb = vec3<f32>(q, v, p); }");
                    self.line("    else if (i < 3.0) { rgb = vec3<f32>(p, v, t); }");
                    self.line("    else if (i < 4.0) { rgb = vec3<f32>(p, q, v); }");
                    self.line("    else if (i < 5.0) { rgb = vec3<f32>(t, p, v); }");
                    self.line("    else { rgb = vec3<f32>(v, p, q); }");
                    self.line("    return rgb;");
                    self.line("}");
                    self.line("");
                }
                "srgb_to_linear" => {
                    self.line("fn gd_srgb_to_linear(c: vec3<f32>) -> vec3<f32> {");
                    self.line("    let cutoff = step(c, vec3<f32>(0.04045));");
                    self.line("    let low = c / 12.92;");
                    self.line(
                        "    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));",
                    );
                    self.line("    return select(high, low, cutoff == vec3<f32>(1.0));");
                    self.line("}");
                    self.line("");
                }
                "linear_to_srgb" => {
                    self.line("fn gd_linear_to_srgb(c: vec3<f32>) -> vec3<f32> {");
                    self.line("    let cutoff = step(c, vec3<f32>(0.0031308));");
                    self.line("    let low = c * 12.92;");
                    self.line(
                        "    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);",
                    );
                    self.line("    return select(high, low, cutoff == vec3<f32>(1.0));");
                    self.line("}");
                    self.line("");
                }
                _ => {}
            }
        }
    }

    fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn declare_local(&mut self, name: &str, ty: DataType) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.push((name.to_string(), ty));
        }
    }

    fn lookup_local(&self, name: &str) -> Option<DataType> {
        for scope in self.scopes.iter().rev() {
            for (n, t) in scope.iter().rev() {
                if n == name {
                    return Some(*t);
                }
            }
        }
        None
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<(), ShaderError> {
        match stmt {
            Stmt::Decl {
                ty,
                name,
                array_size,
                init,
                line,
            } => {
                let wgsl_name = sanitize(name);
                if let Some(size) = array_size {
                    let n = match size {
                        Expr::Int(v, _) => *v as usize,
                        _ => 0,
                    };
                    let elem = uniform_wgsl_type(*ty);
                    if let Some(e) = init {
                        let value = self.emit_expr(e)?;
                        self.line(&format!(
                            "var {}: array<{}, {}> = {};",
                            wgsl_name, elem, n, value.0
                        ));
                    } else {
                        self.line(&format!("var {}: array<{}, {}>;", wgsl_name, elem, n));
                    }
                } else if let Some(e) = init {
                    let value = self.emit_expr(e)?;
                    let value = convert_to(value.0, value.1, *ty);
                    self.line(&format!(
                        "var {}: {} = {};",
                        wgsl_name,
                        ty.wgsl_type(),
                        value
                    ));
                } else {
                    self.line(&format!("var {}: {};", wgsl_name, ty.wgsl_type()));
                }
                self.declare_local(name, *ty);
                let _ = line;
            }
            Stmt::Assign {
                target,
                op,
                value,
                line,
            } => {
                if let Expr::Member {
                    base,
                    member,
                    line: member_line,
                } = target
                {
                    if self.emit_swizzle_assign(base, member, *op, value, *member_line)? {
                        return Ok(());
                    }
                }
                let (lhs, lhs_ty) = self.emit_assign_target(target)?;
                let (rhs, rhs_ty) = self.emit_expr(value)?;
                let text = match op {
                    AssignOp::Set => {
                        let converted = convert_to(rhs, rhs_ty, lhs_ty);
                        format!("{lhs} = {converted};")
                    }
                    _ => {
                        let bin = op.to_bin().unwrap();
                        let bin_ty = binary_result_type(bin, lhs_ty, rhs_ty);
                        let converted = convert_to(rhs, rhs_ty, bin_ty);
                        let op_text = binary_op_text(bin);
                        format!("{lhs} {op_text} {converted};")
                    }
                };
                self.line(&text);
                let _ = line;
            }
            Stmt::Expr(e, _) => {
                let (text, _) = self.emit_expr(e)?;
                self.line(&format!("{text};"));
            }
            Stmt::If {
                cond,
                then_body,
                else_body,
                line,
            } => {
                let (cond_text, _) = self.emit_expr(cond)?;
                self.line(&format!("if ({cond_text}) {{"));
                self.indent += 1;
                self.nonuniform_depth += 1;
                self.scopes.push(Vec::new());
                for s in then_body {
                    self.emit_stmt(s)?;
                }
                self.scopes.pop();
                self.nonuniform_depth -= 1;
                self.indent -= 1;
                if let Some(body) = else_body {
                    self.line("} else {");
                    self.indent += 1;
                    self.nonuniform_depth += 1;
                    self.scopes.push(Vec::new());
                    for s in body {
                        self.emit_stmt(s)?;
                    }
                    self.scopes.pop();
                    self.nonuniform_depth -= 1;
                    self.indent -= 1;
                }
                self.line("}");
                let _ = line;
            }
            Stmt::For {
                init,
                cond,
                step,
                body,
                line,
            } => {
                self.scopes.push(Vec::new());
                self.nonuniform_depth += 1;
                if let Some(i) = init {
                    self.emit_stmt(i)?;
                }
                let cond_text = match cond {
                    Some(c) => {
                        let (t, _) = self.emit_expr(c)?;
                        t
                    }
                    None => "true".to_string(),
                };
                self.line(&format!("for (; {cond_text}; ) {{"));
                self.indent += 1;
                self.scopes.push(Vec::new());
                for s in body {
                    self.emit_stmt(s)?;
                }
                self.scopes.pop();
                self.indent -= 1;
                if let Some(s) = step {
                    match &**s {
                        Stmt::Expr(e, _) => {
                            let (t, _) = self.emit_expr(e)?;
                            self.line(&format!("{t};"));
                        }
                        other => self.emit_stmt(other)?,
                    }
                }
                self.nonuniform_depth -= 1;
                self.scopes.pop();
                self.line("}");
                let _ = line;
            }
            Stmt::While { cond, body, line } => {
                let (cond_text, _) = self.emit_expr(cond)?;
                self.line(&format!("while ({cond_text}) {{"));
                self.indent += 1;
                self.nonuniform_depth += 1;
                self.scopes.push(Vec::new());
                for s in body {
                    self.emit_stmt(s)?;
                }
                self.scopes.pop();
                self.nonuniform_depth -= 1;
                self.indent -= 1;
                self.line("}");
                let _ = line;
            }
            Stmt::Break(_) => self.line("break;"),
            Stmt::Continue(_) => self.line("continue;"),
            Stmt::Discard(_) => self.line("discard;"),
            Stmt::Return(value, _) => match value {
                Some(e) => {
                    let (text, ty) = self.emit_expr(e)?;
                    match self.stage {
                        Stage::Vertex if self.in_stage_entry => {
                            let expected = DataType::Vec4;
                            let text = convert_to(text, ty, expected);
                            self.line(&format!("state.position = {text};"));
                            self.line("return gd_vs_finish(state);");
                        }
                        Stage::Fragment if self.in_stage_entry => {
                            let (name, fty) = self
                                .output_fields
                                .first()
                                .cloned()
                                .unwrap_or_else(|| ("color".into(), DataType::Vec4));
                            let text = convert_to(text, ty, fty);
                            self.line(&format!("state.{name} = {text};"));
                            self.line("return gd_fs_finish(state);");
                        }
                        _ => self.line(&format!("return {text};")),
                    }
                }
                None => match self.stage {
                    Stage::Vertex if self.in_stage_entry => {
                        self.line("return gd_vs_finish(state);")
                    }
                    Stage::Fragment if self.in_stage_entry => {
                        self.line("return gd_fs_finish(state);")
                    }
                    _ => self.line("return;"),
                },
            },
        }
        Ok(())
    }

    /// Whether an expression can be assigned to in WGSL.
    fn is_assignable(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Ident(name, _) => {
                if self.lookup_local(name).is_some() {
                    return true;
                }
                if let Some(v) = self.varying_decls.get(name) {
                    let _ = v;
                    return self.stage == Stage::Vertex;
                }
                if let Some(b) = self.builtin_binding(name) {
                    return b.kind == BuiltinKind::FragmentOutput && self.stage == Stage::Fragment;
                }
                false
            }
            Expr::Index { base, .. } => self.is_assignable(base),
            Expr::Member { base, .. } => self.is_assignable(base),
            _ => false,
        }
    }

    /// Emit an assignment to a component group of a vector.
    ///
    /// WGSL cannot assign to a multi-component swizzle, so the base vector is
    /// copied, the components are updated and the base is written back.
    fn emit_swizzle_assign(
        &mut self,
        base: &Expr,
        member: &str,
        op: AssignOp,
        value: &Expr,
        line: u32,
    ) -> Result<bool, ShaderError> {
        let (base_text, base_ty) = self.emit_expr(base)?;
        if !base_ty.is_vector() {
            return Ok(false);
        }
        let Some(indices) = swizzle_indices(member, base_ty.component_count()) else {
            return Ok(false);
        };
        if !self.is_assignable(base) {
            return Err(ShaderError::new(
                line,
                1,
                format!("cannot assign to '.{member}' of a temporary value"),
            ));
        }

        let swizzle_ty = if indices.len() == 1 {
            scalar_of(base_ty)
        } else {
            scalar_of(base_ty).vector_of(indices.len())
        };
        let (rhs, rhs_ty) = self.emit_expr(value)?;
        let bin = match op.to_bin() {
            Some(bin) => bin,
            None => {
                let bin_ty = swizzle_ty;
                let converted = convert_to(rhs, rhs_ty, bin_ty);
                let swizzle_text: String = indices
                    .iter()
                    .map(|i| "xyzw".as_bytes()[*i] as char)
                    .collect();
                self.temp_counter += 1;
                let tmp = format!("gd_tmp_{}", self.temp_counter);
                let mut lines: Vec<String> = Vec::new();
                lines.push(format!("var {tmp} = {base_text};"));
                if indices.len() == 1 {
                    lines.push(format!("{tmp}.{swizzle_text} = {converted};"));
                } else {
                    self.temp_counter += 1;
                    let val = format!("gd_val_{}", self.temp_counter);
                    lines.push(format!("let {val} = {converted};"));
                    let mut args: Vec<String> = Vec::with_capacity(base_ty.component_count());
                    for component in 0..base_ty.component_count() {
                        match indices.iter().position(|i| *i == component) {
                            Some(slot) => {
                                args.push(format!("{val}.{}", "xyzw".as_bytes()[slot] as char))
                            }
                            None => {
                                args.push(format!("{tmp}.{}", "xyzw".as_bytes()[component] as char))
                            }
                        }
                    }
                    lines.push(format!(
                        "{tmp} = vec{}<f32>({});",
                        base_ty.component_count(),
                        args.join(", ")
                    ));
                }
                lines.push(format!("{base_text} = {tmp};"));
                for line in lines {
                    self.line(&line);
                }
                return Ok(true);
            }
        };
        let bin_ty = binary_result_type(bin, swizzle_ty, rhs_ty);
        let converted = convert_to(rhs, rhs_ty, bin_ty);
        let op_text = binary_op_text(bin);

        self.temp_counter += 1;
        let tmp = format!("gd_tmp_{}", self.temp_counter);
        let swizzle_text: String = indices
            .iter()
            .map(|i| "xyzw".as_bytes()[*i] as char)
            .collect();

        let mut lines: Vec<String> = Vec::new();
        lines.push(format!("var {tmp} = {base_text};"));
        if indices.len() == 1 {
            let value_expr = match op {
                AssignOp::Set => converted,
                _ => format!("{tmp}.{swizzle_text} {op_text} {converted}"),
            };
            lines.push(format!("{tmp}.{swizzle_text} = {value_expr};"));
        } else {
            self.temp_counter += 1;
            let val = format!("gd_val_{}", self.temp_counter);
            let value_expr = match op {
                AssignOp::Set => converted,
                _ => format!("{tmp}.{swizzle_text} {op_text} {converted}"),
            };
            lines.push(format!("let {val} = {value_expr};"));
            let mut args: Vec<String> = Vec::with_capacity(base_ty.component_count());
            for component in 0..base_ty.component_count() {
                match indices.iter().position(|i| *i == component) {
                    Some(slot) => args.push(format!("{val}.{}", "xyzw".as_bytes()[slot] as char)),
                    None => args.push(format!("{tmp}.{}", "xyzw".as_bytes()[component] as char)),
                }
            }
            lines.push(format!(
                "{tmp} = vec{}<f32>({});",
                base_ty.component_count(),
                args.join(", ")
            ));
        }
        lines.push(format!("{base_text} = {tmp};"));

        for line in lines {
            self.line(&line);
        }
        Ok(true)
    }

    fn emit_assign_target(&mut self, target: &Expr) -> Result<(String, DataType), ShaderError> {
        match target {
            Expr::Ident(name, line) => {
                if let Some(ty) = self.lookup_local(name) {
                    return Ok((sanitize(name), ty));
                }
                if let Some(v) = self.varying_decls.get(name) {
                    if self.stage == Stage::Vertex {
                        let member = self
                            .shared_varyings
                            .iter()
                            .find(|s| s.user && s.godot == *name)
                            .map(|s| s.member.clone())
                            .unwrap_or_else(|| format!("v_{}", sanitize(name)));
                        return Ok((format!("state.{member}"), v.ty));
                    }
                }
                if let Some(b) = self.builtin_binding(name) {
                    if b.kind == BuiltinKind::FragmentOutput {
                        let field = self
                            .output_fields
                            .iter()
                            .find(|(n, _)| *n == b.wgsl)
                            .map(|(n, _)| n.clone())
                            .unwrap_or_else(|| b.wgsl.clone());
                        return Ok((format!("state.{field}"), b.ty));
                    }
                }
                Err(ShaderError::new(
                    *line,
                    1,
                    format!("cannot assign to '{name}'"),
                ))
            }
            Expr::Index {
                base,
                index,
                line: _,
            } => {
                let (base_text, base_ty) = self.emit_expr(base)?;
                let (index_text, _) = self.emit_expr(index)?;
                let elem = element_type(base_ty);
                Ok((format!("{base_text}[{index_text}]"), elem))
            }
            _ => Err(ShaderError::new(
                target.line(),
                1,
                "invalid assignment target",
            )),
        }
    }

    fn builtin_binding(&self, name: &str) -> Option<&BuiltinBinding> {
        self.builtin_bindings.iter().find(|b| b.godot == name)
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<(String, DataType), ShaderError> {
        match expr {
            Expr::Int(v, _) => Ok((format!("{v}i"), DataType::Int)),
            Expr::Float(v, _) => Ok((format!("{:?}", v), DataType::Float)),
            Expr::Bool(v, _) => Ok((format!("{v}"), DataType::Bool)),
            Expr::Ident(name, line) => self.emit_ident(name, *line),
            Expr::Call { name, args, line } => self.emit_call(name, args, *line),
            Expr::Index {
                base,
                index,
                line: _,
            } => {
                let (base_text, base_ty) = self.emit_expr(base)?;
                let (index_text, _) = self.emit_expr(index)?;
                Ok((format!("{base_text}[{index_text}]"), element_type(base_ty)))
            }
            Expr::Member { base, member, line } => {
                let (base_text, base_ty) = self.emit_expr(base)?;
                if base_ty.is_vector() {
                    let indices =
                        swizzle_indices(member, base_ty.component_count()).ok_or_else(|| {
                            ShaderError::new(
                                *line,
                                1,
                                format!("invalid component '.{member}' for {base_ty}"),
                            )
                        })?;
                    let wgsl: String = indices.iter().map(|i| ["x", "y", "z", "w"][*i]).collect();
                    let ty = if indices.len() == 1 {
                        scalar_of(base_ty)
                    } else {
                        scalar_of(base_ty).vector_of(indices.len())
                    };
                    return Ok((format!("{base_text}.{wgsl}"), ty));
                }
                if base_ty.is_matrix() {
                    let index: usize = member.parse().map_err(|_| {
                        ShaderError::new(*line, 1, format!("invalid matrix column '.{member}'"))
                    })?;
                    if index >= base_ty.component_count() {
                        return Err(ShaderError::new(
                            *line,
                            1,
                            format!("matrix column {index} out of range"),
                        ));
                    }
                    return Ok((format!("{base_text}[{index}]"), column_vector_type(base_ty)));
                }
                Err(ShaderError::new(
                    *line,
                    1,
                    format!("cannot access '.{member}' on {base_ty}"),
                ))
            }
            Expr::Unary {
                op,
                expr: inner,
                line,
            } => {
                let (text, ty) = self.emit_expr(inner)?;
                match op {
                    UnOp::Neg => Ok((format!("-({text})"), ty)),
                    UnOp::Not => Ok((format!("!({text})"), DataType::Bool)),
                    UnOp::BitNot => Ok((format!("~({text})"), ty)),
                    UnOp::PreInc | UnOp::PreDec | UnOp::PostInc | UnOp::PostDec => {
                        let delta = if matches!(op, UnOp::PreInc | UnOp::PostInc) {
                            "1"
                        } else {
                            "-1"
                        };
                        let op_text = if matches!(op, UnOp::PreInc | UnOp::PostInc) {
                            "+="
                        } else {
                            "-="
                        };
                        Ok((format!("{text} {op_text} {delta}"), ty))
                    }
                }
                .map(|(t, ty)| {
                    let _ = line;
                    (t, ty)
                })
            }
            Expr::Binary {
                op,
                lhs,
                rhs,
                line: _,
            } => {
                let (lhs_text, lhs_ty) = self.emit_expr(lhs)?;
                let (rhs_text, rhs_ty) = self.emit_expr(rhs)?;
                let result = binary_result_type(*op, lhs_ty, rhs_ty);
                let rhs_text = convert_to(rhs_text, rhs_ty, operand_type(*op, lhs_ty, rhs_ty));
                let lhs_text = convert_to(lhs_text, lhs_ty, operand_type(*op, lhs_ty, rhs_ty));
                let text = format!("({lhs_text} {} {rhs_text})", binary_op_text(*op));
                Ok((text, result))
            }
            Expr::Ternary {
                cond,
                then_value,
                else_value,
                line,
            } => {
                let (cond_text, _) = self.emit_expr(cond)?;
                let (then_text, then_ty) = self.emit_expr(then_value)?;
                let (else_text, else_ty) = self.emit_expr(else_value)?;
                let result = if then_ty == else_ty {
                    then_ty
                } else if then_ty.is_numeric() && else_ty.is_numeric() {
                    promote(then_ty, else_ty)
                } else {
                    then_ty
                };
                let then_text = convert_to(then_text, then_ty, result);
                let else_text = convert_to(else_text, else_ty, result);
                let _ = line;
                Ok((
                    format!("select({else_text}, {then_text}, {cond_text})"),
                    result,
                ))
            }
            Expr::Array(items, line) => {
                let mut parts = Vec::new();
                let mut item_ty = DataType::Float;
                for i in items {
                    let (t, ty) = self.emit_expr(i)?;
                    item_ty = ty;
                    parts.push(t);
                }
                let _ = line;
                Ok((
                    format!(
                        "array<{}, {}>({})",
                        item_ty.wgsl_type(),
                        items.len(),
                        parts.join(", ")
                    ),
                    item_ty,
                ))
            }
        }
    }

    fn emit_ident(&mut self, name: &str, line: u32) -> Result<(String, DataType), ShaderError> {
        if let Some(ty) = self.lookup_local(name) {
            return Ok((sanitize(name), ty));
        }
        if let Some(c) = self.const_decls.get(name) {
            return Ok((sanitize(name), c.ty));
        }
        if self.value_uniforms.iter().any(|u| u.name == name) {
            let ty = self
                .value_uniforms
                .iter()
                .find(|u| u.name == name)
                .map(|u| u.ty)
                .unwrap_or(DataType::Float);
            return Ok((format!("material.{}", sanitize(name)), ty));
        }
        if let Some(u) = self.texture_uniforms.iter().find(|u| u.name == name) {
            return Ok((sanitize(name), u.ty));
        }
        if let Some(v) = self.varying_decls.get(name) {
            let member = self
                .shared_varyings
                .iter()
                .find(|s| s.user && s.godot == *name)
                .map(|s| s.member.clone())
                .unwrap_or_else(|| format!("v_{}", sanitize(name)));
            return Ok((format!("input.{member}"), v.ty));
        }

        match self.stage {
            Stage::Vertex => {
                if let Some(v) = self.vertex_inputs.iter().find(|v| v.godot == name) {
                    return Ok((v.wgsl.clone(), v.ty));
                }
                if name == "POINT_SIZE" && self.ast.mode == ShaderMode::CanvasItem {
                    return Ok(("point_size".to_string(), DataType::Float));
                }
                if let Some(b) = self.builtin_binding(name) {
                    if b.kind == BuiltinKind::SceneGlobal {
                        let text = if b.ty == DataType::Vec3 && b.wgsl == "camera_position" {
                            "scene.camera_position.xyz".to_string()
                        } else {
                            format!("scene.{}", b.wgsl)
                        };
                        return Ok((text, b.ty));
                    }
                }
            }
            Stage::Fragment => {
                if let Some(b) = self.builtin_binding(name) {
                    match b.kind {
                        BuiltinKind::SceneGlobal => {
                            let text = if b.ty == DataType::Vec3 && b.wgsl == "camera_position" {
                                "scene.camera_position.xyz".to_string()
                            } else {
                                format!("scene.{}", b.wgsl)
                            };
                            return Ok((text, b.ty));
                        }
                        BuiltinKind::FragmentComputed => {
                            let text = match b.wgsl.as_str() {
                                "position" => "input.position.xy".to_string(),
                                other => other.to_string(),
                            };
                            return Ok((text, b.ty));
                        }
                        BuiltinKind::FragmentOutput => {
                            let field = self
                                .output_fields
                                .iter()
                                .find(|(n, _)| *n == b.wgsl)
                                .map(|(n, _)| n.clone())
                                .unwrap_or_else(|| b.wgsl.clone());
                            return Ok((format!("state.{field}"), b.ty));
                        }
                        BuiltinKind::BuiltinTexture => {
                            return Ok((sanitize(&b.wgsl), b.ty));
                        }
                        _ => {}
                    }
                }
                if let Some(s) = self.shared_varyings.iter().find(|s| s.godot == name) {
                    return Ok((format!("input.{}", s.member), s.ty));
                }
            }
            _ => {}
        }

        if let Some(b) = self.builtin_binding(name) {
            if b.kind == BuiltinKind::BuiltinTexture {
                return Ok((sanitize(&b.wgsl), b.ty));
            }
        }

        Err(ShaderError::new(
            line,
            1,
            format!("unknown identifier '{name}'"),
        ))
    }

    fn emit_call(
        &mut self,
        name: &str,
        args: &[Expr],
        line: u32,
    ) -> Result<(String, DataType), ShaderError> {
        if let Some(f) = self.funcs.get(name).copied() {
            let mut parts = Vec::new();
            let mut arg_types = Vec::new();
            for (i, a) in args.iter().enumerate() {
                let (text, ty) = self.emit_expr(a)?;
                let expected = f.params.get(i).map(|p| p.ty);
                let text = match expected {
                    Some(t) => convert_to(text, ty, t),
                    None => text,
                };
                arg_types.push(ty);
                parts.push(text);
            }
            let ret = f.ret.unwrap_or(DataType::Void);
            let call_name = user_fn_name(name, self.stage);
            return Ok((format!("{call_name}({})", parts.join(", ")), ret));
        }

        if let Some(stripped) = name.strip_suffix("[]") {
            let ty = DataType::from_name(stripped).unwrap_or(DataType::Float);
            let mut parts = Vec::new();
            for a in args {
                let (text, _) = self.emit_expr(a)?;
                parts.push(text);
            }
            let elem = uniform_wgsl_type(ty);
            return Ok((
                format!("array<{}, {}>({})", elem, args.len(), parts.join(", ")),
                ty,
            ));
        }

        if let Some(ty) = DataType::from_name(name) {
            return self.emit_constructor(ty, args, line);
        }

        if !builtins::is_builtin_function(name) {
            return Err(ShaderError::new(
                line,
                1,
                format!("unknown function '{name}'"),
            ));
        }

        let mut arg_texts = Vec::new();
        let mut arg_types = Vec::new();
        for a in args {
            let (text, ty) = self.emit_expr(a)?;
            arg_types.push(ty);
            arg_texts.push(text);
        }

        let ret = builtins::builtin_call_return(name, &arg_types).unwrap_or(DataType::Float);
        let text = self.map_builtin_call(name, &arg_texts, &arg_types, ret)?;
        Ok((text, ret))
    }

    fn emit_constructor(
        &mut self,
        ty: DataType,
        args: &[Expr],
        line: u32,
    ) -> Result<(String, DataType), ShaderError> {
        let mut parts = Vec::new();
        let mut arg_types = Vec::new();
        for a in args {
            let (text, aty) = self.emit_expr(a)?;
            arg_types.push(aty);
            parts.push(text);
        }
        if ty == DataType::Bool {
            if let Some(first) = parts.first() {
                return Ok((first.clone(), DataType::Bool));
            }
        }
        if ty == DataType::Int {
            if let Some(first) = parts.first() {
                return Ok((format!("i32({first})"), DataType::Int));
            }
        }
        if ty == DataType::UInt {
            if let Some(first) = parts.first() {
                return Ok((format!("u32({first})"), DataType::UInt));
            }
        }
        if ty == DataType::Float {
            if let Some(first) = parts.first() {
                return Ok((format!("f32({first})"), DataType::Float));
            }
        }
        let wgsl = ty.wgsl_type();
        let converted: Vec<String> = parts
            .iter()
            .zip(arg_types.iter())
            .map(|(text, aty)| {
                let target = constructor_component_type(ty, *aty);
                convert_to(text.clone(), *aty, target)
            })
            .collect();
        if converted.is_empty() {
            return Err(ShaderError::new(
                line,
                1,
                format!("constructor '{ty}' needs at least one argument"),
            ));
        }
        Ok((format!("{wgsl}({})", converted.join(", ")), ty))
    }

    fn map_builtin_call(
        &mut self,
        name: &str,
        args: &[String],
        arg_types: &[DataType],
        ret: DataType,
    ) -> Result<String, ShaderError> {
        let a = |i: usize| args.get(i).cloned().unwrap_or_default();
        let text = match name {
            "mod" => {
                self.helpers.insert("mod");
                format!("gd_mod({}, {})", a(0), a(1))
            }
            "is_equal_approx" => {
                self.helpers.insert("is_equal_approx");
                format!("gd_is_equal_approx({}, {})", a(0), a(1))
            }
            "is_zero_approx" => {
                self.helpers.insert("is_zero_approx");
                format!("gd_is_zero_approx({})", a(0))
            }
            "rgb2hsv" => {
                self.helpers.insert("rgb2hsv");
                format!("gd_rgb2hsv({})", a(0))
            }
            "hsv2rgb" => {
                self.helpers.insert("hsv2rgb");
                format!("gd_hsv2rgb({})", a(0))
            }
            "srgb_to_linear" => {
                self.helpers.insert("srgb_to_linear");
                format!("gd_srgb_to_linear({})", a(0))
            }
            "linear_to_srgb" => {
                self.helpers.insert("linear_to_srgb");
                format!("gd_linear_to_srgb({})", a(0))
            }
            "not" => format!("!({})", a(0)),
            "inversesqrt" => format!("inverseSqrt({})", a(0)),
            "fract" => format!("fract({})", a(0)),
            "mix" => format!("mix({}, {}, {})", a(0), a(1), a(2)),
            "step" => format!("step({}, {})", a(0), a(1)),
            "smoothstep" => format!("smoothstep({}, {}, {})", a(0), a(1), a(2)),
            "clamp" => format!("clamp({}, {}, {})", a(0), a(1), a(2)),
            "min" | "max" => format!("{name}({}, {})", a(0), a(1)),
            "faceforward" => format!("faceForward({}, {}, {})", a(0), a(1), a(2)),
            "refract" => format!("refract({}, {}, {})", a(0), a(1), a(2)),
            "transpose" => format!("transpose({})", a(0)),
            "inverse" => format!("inverse({})", a(0)),
            "floatBitsToInt" => format!("bitcast<i32>({})", a(0)),
            "floatBitsToUint" => format!("bitcast<u32>({})", a(0)),
            "intBitsToFloat" | "uintBitsToFloat" => format!("bitcast<f32>({})", a(0)),
            "dFdx" => format!("dpdx({})", a(0)),
            "dFdy" => format!("dpdy({})", a(0)),
            "fwidth" => format!("fwidth({})", a(0)),
            "degrees" => format!("degrees({})", a(0)),
            "radians" => format!("radians({})", a(0)),
            "texture" | "textureLod" | "textureGrad" | "textureProj" => {
                let sampler = format!("{}_sampler", sanitize(&a(0)));
                let coord = match name {
                    "textureProj" => {
                        let parts = a(1)
                            .split_once('.')
                            .map(|(x, y)| (x.to_string(), y.to_string()));
                        match parts {
                            Some((x, y)) => format!("vec2<f32>({x}, {y}) / {y}"),
                            None => a(1),
                        }
                    }
                    _ => a(1),
                };
                match name {
                    "textureLod" => format!(
                        "textureSampleLevel({}, {}, {}, {})",
                        a(0),
                        sampler,
                        coord,
                        a(2)
                    ),
                    "textureGrad" => {
                        if self.nonuniform_depth > 0 {
                            if self.has_gradients {
                                format!(
                                    "textureSampleGrad({}, {}, {}, gd_grad_dx, gd_grad_dy)",
                                    a(0),
                                    sampler,
                                    coord
                                )
                            } else {
                                format!("textureSampleLevel({}, {}, {}, 0.0)", a(0), sampler, coord)
                            }
                        } else {
                            format!(
                                "textureSampleGrad({}, {}, {}, {}, {})",
                                a(0),
                                sampler,
                                coord,
                                a(2),
                                a(3)
                            )
                        }
                    }
                    "texture" => {
                        if self.stage == Stage::Vertex {
                            format!("textureSampleLevel({}, {}, {}, 0.0)", a(0), sampler, coord)
                        } else if self.nonuniform_depth > 0 {
                            if self.has_gradients {
                                format!(
                                    "textureSampleGrad({}, {}, {}, gd_grad_dx, gd_grad_dy)",
                                    a(0),
                                    sampler,
                                    coord
                                )
                            } else {
                                format!("textureSampleLevel({}, {}, {}, 0.0)", a(0), sampler, coord)
                            }
                        } else {
                            format!("textureSample({}, {}, {})", a(0), sampler, coord)
                        }
                    }
                    _ => a(0),
                }
            }
            "textureSize" => {
                let dim = if arg_types
                    .first()
                    .map(|t| matches!(t, DataType::Sampler3D))
                    .unwrap_or(false)
                {
                    "3u"
                } else {
                    "2u"
                };
                format!("vec2<u32>(textureDimensions({}, {}))", a(0), dim)
            }
            "texelFetch" => {
                let coord = format!("vec2<i32>({})", a(1));
                if arg_types.len() > 2 {
                    format!("textureLoad({}, {}, {})", a(0), coord, a(2))
                } else {
                    format!("textureLoad({}, {}, 0)", a(0), coord)
                }
            }
            "textureQueryLod" => format!("textureSampleLevel({}, {}, 0.0)", a(0), a(1)),
            "saturate" => format!("clamp({}, vec4<f32>(0.0), vec4<f32>(1.0))", a(0)),
            "determinant" => format!("determinant({})", a(0)),
            "length" => format!("length({})", a(0)),
            "distance" => format!("distance({}, {})", a(0), a(1)),
            "dot" => format!("dot({}, {})", a(0), a(1)),
            "cross" => format!("cross({}, {})", a(0), a(1)),
            "normalize" => format!("normalize({})", a(0)),
            "reflect" => format!("reflect({}, {})", a(0), a(1)),
            "atan2" => format!("atan2({}, {})", a(0), a(1)),
            "fma" => format!("fma({}, {}, {})", a(0), a(1), a(2)),
            "roundi" => format!("i32(round({}))", a(0)),
            "roundf" => format!("f32(round({}))", a(0)),
            _ => {
                let joined = args.join(", ");
                format!("{name}({joined})")
            }
        };
        let _ = ret;
        Ok(text)
    }
}

fn align_up(value: u32, alignment: u32) -> u32 {
    if alignment == 0 {
        return value;
    }
    value.div_ceil(alignment) * alignment
}

fn uniform_wgsl_type(ty: DataType) -> String {
    match ty {
        DataType::Bool => "u32".to_string(),
        other => other.wgsl_type().to_string(),
    }
}

fn uniform_hint_flags(u: &UniformDecl) -> u32 {
    let mut flags = 0u32;
    for h in &u.hints {
        match h {
            Hint::SourceColor => flags |= TEX_FLAG_SOURCE_COLOR,
            Hint::Normal => flags |= TEX_FLAG_NORMAL_ROUGHNESS_TEXTURE,
            Hint::Roughness => flags |= TEX_FLAG_NORMAL_ROUGHNESS_TEXTURE,
            Hint::Metallic => flags |= TEX_FLAG_NORMAL_ROUGHNESS_TEXTURE,
            _ => {}
        }
    }
    flags
}

fn texture_hint_flags(u: &UniformDecl) -> u32 {
    let mut flags = 0u32;
    for h in &u.hints {
        match h {
            Hint::FilterNearest => flags |= TEX_FLAG_FILTER_NEAREST,
            Hint::FilterLinear => flags |= TEX_FLAG_FILTER_LINEAR,
            Hint::FilterMipmap => flags |= TEX_FLAG_FILTER_MIPMAP,
            Hint::FilterLinearMipmap => flags |= TEX_FLAG_FILTER_LINEAR_MIPMAP,
            Hint::FilterAnisotropic => flags |= TEX_FLAG_FILTER_ANISOTROPIC,
            Hint::RepeatEnable => flags |= TEX_FLAG_REPEAT_ENABLE,
            Hint::RepeatDisable => flags |= TEX_FLAG_REPEAT_DISABLE,
            Hint::SourceColor => flags |= TEX_FLAG_SOURCE_COLOR,
            Hint::ScreenTexture => flags |= TEX_FLAG_SCREEN_TEXTURE,
            Hint::DepthTexture => flags |= TEX_FLAG_DEPTH_TEXTURE,
            Hint::NormalRoughnessTexture => flags |= TEX_FLAG_NORMAL_ROUGHNESS_TEXTURE,
            Hint::TransmissionTexture => flags |= TEX_FLAG_TRANSMISSION_TEXTURE,
            Hint::RefractionTexture => flags |= TEX_FLAG_REFRACTION_TEXTURE,
            _ => {}
        }
    }
    flags
}

fn default_value(ty: &DataType) -> String {
    match ty {
        DataType::Bool => "false".to_string(),
        DataType::Int | DataType::UInt => "0".to_string(),
        DataType::Float => "0.0".to_string(),
        DataType::BVec2 => "vec2<bool>(false)".to_string(),
        DataType::BVec3 => "vec3<bool>(false)".to_string(),
        DataType::BVec4 => "vec4<bool>(false)".to_string(),
        DataType::IVec2 => "vec2<i32>(0)".to_string(),
        DataType::IVec3 => "vec3<i32>(0)".to_string(),
        DataType::IVec4 => "vec4<i32>(0)".to_string(),
        DataType::UVec2 => "vec2<u32>(0u)".to_string(),
        DataType::UVec3 => "vec3<u32>(0u)".to_string(),
        DataType::UVec4 => "vec4<u32>(0u)".to_string(),
        DataType::Vec2 => "vec2<f32>(0.0)".to_string(),
        DataType::Vec3 => "vec3<f32>(0.0)".to_string(),
        DataType::Vec4 => "vec4<f32>(0.0)".to_string(),
        DataType::Mat2 => "mat2x2<f32>(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0))".to_string(),
        DataType::Mat3 => {
            "mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0))"
                .to_string()
        }
        DataType::Mat4 => "mat4x4<f32>(vec4<f32>(1.0, 0.0, 0.0, 0.0), vec4<f32>(0.0, 1.0, 0.0, 0.0), vec4<f32>(0.0, 0.0, 1.0, 0.0), vec4<f32>(0.0, 0.0, 0.0, 1.0))".to_string(),
        _ => "0.0".to_string(),
    }
}

fn scalar_of(ty: DataType) -> DataType {
    match ty.scalar_kind() {
        ScalarKind::Bool => DataType::Bool,
        ScalarKind::Int => DataType::Int,
        ScalarKind::Uint => DataType::UInt,
        ScalarKind::Float => DataType::Float,
    }
}

fn column_vector_type(ty: DataType) -> DataType {
    match ty {
        DataType::Mat2 => DataType::Vec2,
        DataType::Mat3 => DataType::Vec3,
        DataType::Mat4 => DataType::Vec4,
        other => other,
    }
}

fn swizzle_indices(member: &str, count: usize) -> Option<Vec<usize>> {
    if member.is_empty() || member.len() > 4 {
        return None;
    }
    let mut out = Vec::with_capacity(member.len());
    for c in member.chars() {
        let index = match c {
            'x' | 'r' => 0,
            'y' | 'g' => 1,
            'z' | 'b' => 2,
            'w' | 'a' => 3,
            _ => return None,
        };
        if index >= count {
            return None;
        }
        out.push(index);
    }
    Some(out)
}

fn element_type(ty: DataType) -> DataType {
    match ty {
        DataType::BVec2 | DataType::IVec2 | DataType::UVec2 | DataType::Vec2 => DataType::Float,
        DataType::BVec3 | DataType::IVec3 | DataType::UVec3 | DataType::Vec3 => DataType::Float,
        DataType::BVec4 | DataType::IVec4 | DataType::UVec4 | DataType::Vec4 => DataType::Float,
        DataType::Mat2 => DataType::Vec2,
        DataType::Mat3 => DataType::Vec3,
        DataType::Mat4 => DataType::Vec4,
        other => other,
    }
}

fn promote(a: DataType, b: DataType) -> DataType {
    let sa = a.scalar_kind();
    let sb = b.scalar_kind();
    let kind = if sa == ScalarKind::Float || sb == ScalarKind::Float {
        ScalarKind::Float
    } else if sa == ScalarKind::Uint || sb == ScalarKind::Uint {
        ScalarKind::Uint
    } else {
        ScalarKind::Int
    };
    let count = a.component_count().max(b.component_count());
    match kind {
        ScalarKind::Bool => DataType::Bool.vector_of(count),
        ScalarKind::Int => DataType::Int.vector_of(count),
        ScalarKind::Uint => DataType::UInt.vector_of(count),
        ScalarKind::Float => DataType::Float.vector_of(count),
    }
}

fn operand_type(op: BinOp, lhs: DataType, rhs: DataType) -> DataType {
    match op {
        BinOp::LogicalAnd | BinOp::LogicalOr => DataType::Bool,
        BinOp::Equal
        | BinOp::NotEqual
        | BinOp::Less
        | BinOp::LessEqual
        | BinOp::Greater
        | BinOp::GreaterEqual => lhs,
        BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::ShiftLeft | BinOp::ShiftRight => lhs,
        BinOp::Mul => {
            if lhs.is_matrix() || rhs.is_matrix() {
                lhs
            } else {
                promote(lhs, rhs)
            }
        }
        _ => promote(lhs, rhs),
    }
}

fn binary_result_type(op: BinOp, lhs: DataType, rhs: DataType) -> DataType {
    match op {
        BinOp::LogicalAnd | BinOp::LogicalOr => DataType::Bool,
        BinOp::Equal
        | BinOp::NotEqual
        | BinOp::Less
        | BinOp::LessEqual
        | BinOp::Greater
        | BinOp::GreaterEqual => DataType::Bool,
        BinOp::Mul => {
            if lhs.is_matrix() && rhs.is_vector() {
                rhs
            } else if lhs.is_matrix() || (lhs.is_vector() && rhs.is_matrix()) {
                lhs
            } else {
                promote(lhs, rhs)
            }
        }
        BinOp::Add | BinOp::Sub => {
            if lhs.is_matrix() || rhs.is_matrix() {
                lhs
            } else {
                promote(lhs, rhs)
            }
        }
        _ => promote(lhs, rhs),
    }
}

fn binary_op_text(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::BitAnd => "&",
        BinOp::BitOr => "|",
        BinOp::BitXor => "^",
        BinOp::ShiftLeft => "<<",
        BinOp::ShiftRight => ">>",
        BinOp::Less => "<",
        BinOp::LessEqual => "<=",
        BinOp::Greater => ">",
        BinOp::GreaterEqual => ">=",
        BinOp::Equal => "==",
        BinOp::NotEqual => "!=",
        BinOp::LogicalAnd => "&&",
        BinOp::LogicalOr => "||",
    }
}

fn convert_to(text: String, from: DataType, to: DataType) -> String {
    if from == to {
        return text;
    }
    if to == DataType::Void || from == DataType::Void {
        return text;
    }
    if from.is_sampler() || to.is_sampler() {
        return text;
    }
    let from_kind = from.scalar_kind();
    let to_kind = to.scalar_kind();
    let count = to.component_count();
    if from_kind == to_kind && from.component_count() == count {
        return text;
    }
    let target = DataType::Float.vector_of(count);
    let target = match to_kind {
        ScalarKind::Float => target,
        ScalarKind::Int => DataType::Int.vector_of(count),
        ScalarKind::Uint => DataType::UInt.vector_of(count),
        ScalarKind::Bool => DataType::Bool.vector_of(count),
    };
    if target == from {
        return text;
    }
    format!("{}({})", target.wgsl_type(), text)
}

fn constructor_component_type(target: DataType, arg: DataType) -> DataType {
    let target_scalar = scalar_of(target);
    if arg.is_vector() {
        target_scalar.vector_of(arg.component_count())
    } else {
        target_scalar
    }
}
