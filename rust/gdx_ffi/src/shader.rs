//! SPIR-V ingestion for Godot shaders. Godot's RD renderers hand the device
//! Vulkan SPIR-V; wgpu consumes WGSL. naga 30 translates between them, maps
//! Vulkan push constants to WGSL `var<immediate>` (natively backed by
//! [`wgpu::Features::IMMEDIATES`] / `RenderPass::set_immediates`) and keeps
//! descriptor `set`/`binding` decorations, so bind group indices match the
//! original Vulkan layout one-to-one.

use std::collections::BTreeMap;

use crate::consts::PUSH_CONSTANT_GROUP;

/// One bindable resource slot reflected from a shader.
#[derive(Debug, Clone)]
pub enum BindingKind {
    Texture {
        sample_type: SampleType,
        dimension: TextureDimension,
        multisampled: bool,
        arrayed: bool,
    },
    Sampler {
        comparison: bool,
    },
    UniformBuffer {
        min_size: u64,
    },
    StorageBuffer {
        read_only: bool,
    },
    StorageTexture {
        format: Option<wgpu::TextureFormat>,
        dimension: TextureDimension,
        arrayed: bool,
        write_only: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleType {
    Float,
    Uint,
    Sint,
    Depth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureDimension {
    D1,
    D2,
    D3,
    Cube,
}

impl TextureDimension {
    pub fn to_wgpu(self) -> wgpu::TextureViewDimension {
        match self {
            TextureDimension::D1 => wgpu::TextureViewDimension::D1,
            TextureDimension::D2 => wgpu::TextureViewDimension::D2,
            TextureDimension::D3 => wgpu::TextureViewDimension::D3,
            TextureDimension::Cube => wgpu::TextureViewDimension::Cube,
        }
    }
}

/// A named pipeline-overridable constant (WGSL `override`), produced from
/// SPIR-V specialization constants.
#[derive(Debug, Clone)]
pub struct OverrideInfo {
    pub name: String,
    pub id: Option<u32>,
}

/// Reflection result for a whole shader (one or more stages).
#[derive(Debug, Clone, Default)]
pub struct ShaderReflection {
    /// group -> binding -> kind.
    pub groups: BTreeMap<u32, BTreeMap<u32, BindingKind>>,
    /// Bit mask of vertex input locations used by the vertex stage.
    pub vertex_input_mask: u64,
    /// Workgroup size of the compute stage (zeros when absent).
    pub workgroup_size: [u32; 3],
    /// Pipeline-overridable constants exposed by any stage.
    pub overrides: Vec<OverrideInfo>,
}

/// Translate one SPIR-V stage module to WGSL and reflect its resources.
pub fn translate_spirv(spirv: &[u8]) -> Result<(String, ShaderReflection), String> {
    let spirv = &crate::spirv_split::split_combined_samplers(spirv)?;
    let options = naga::front::spv::Options {
        adjust_coordinate_space: false,
        strict_capabilities: false,
        block_ctx_dump_prefix: None,
    };
    let module = naga::front::spv::parse_u8_slice(spirv, &options)
        .map_err(|e| format!("SPIR-V parse failed: {:?}", e))?;
    finalize(module)
}

/// Re-assemble a multi-stage shader: merge every stage's SPIR-V into one WGSL
/// module. Godot passes stages separately; each stage keeps its own
/// entry-point, so we emit one WGSL module per stage and keep a Vec of them
/// keyed by stage. The `stage_spirvs` are (stage_bit, spirv) pairs.
pub fn translate_stages(
    stage_spirvs: &[(u32, Vec<u8>)],
) -> Result<(Vec<(u32, String)>, ShaderReflection), String> {
    if stage_spirvs.is_empty() {
        return Err("no shader stages".into());
    }
    let mut modules = Vec::new();
    for (stage, spv) in stage_spirvs {
        let spv = &crate::spirv_split::split_combined_samplers(spv)?;
        let options = naga::front::spv::Options {
            adjust_coordinate_space: false,
            strict_capabilities: false,
            block_ctx_dump_prefix: None,
        };
        let module = naga::front::spv::parse_u8_slice(spv, &options)
            .map_err(|e| format!("SPIR-V parse failed (stage {}): {:?}", stage, e))?;
        modules.push((*stage, module));
    }
    merge_and_emit(modules)
}

/// Merge all stage modules into a single naga module (union of globals and
/// functions with renamed entry points), then validate and emit WGSL.
fn merge_and_emit(
    modules: Vec<(u32, naga::Module)>,
) -> Result<(Vec<(u32, String)>, ShaderReflection), String> {
    // Per-stage WGSL is the robust path: naga entry-point merging across
    // modules risks name collisions and cross-stage coupling. We validate and
    // emit each stage independently and concatenate nothing; the caller keeps
    // one WGSL string per stage. Reflection is the union of all stages.
    let mut wgsles = Vec::new();
    let mut reflection = ShaderReflection::default();
    let mut seen_groups: BTreeMap<u32, BTreeMap<u32, BindingKind>> = BTreeMap::new();
    let mut seen_overrides: BTreeMap<String, OverrideInfo> = BTreeMap::new();

    for (stage, module) in modules {
        let (wgsl, stage_reflection) = finalize(module)?;
        // Per-stage override of the entry-point name is unnecessary: each
        // stage becomes its own wgpu ShaderModule.
        wgsles.push((stage, wgsl));
        for (group, bindings) in stage_reflection.groups {
            let entry = seen_groups.entry(group).or_default();
            for (binding, kind) in bindings {
                match entry.get(&binding) {
                    Some(existing)
                        if std::mem::discriminant(existing) != std::mem::discriminant(&kind) =>
                    {
                        return Err(format!(
                            "binding conflict: group {} binding {} used with different kinds across stages",
                            group, binding
                        ));
                    }
                    _ => {
                        entry.insert(binding, kind);
                    }
                }
            }
        }
        if stage_reflection.vertex_input_mask != 0 {
            reflection.vertex_input_mask |= stage_reflection.vertex_input_mask;
        }
        if stage_reflection.workgroup_size != [0, 0, 0] {
            reflection.workgroup_size = stage_reflection.workgroup_size;
        }
        for o in stage_reflection.overrides {
            seen_overrides.entry(o.name.clone()).or_insert(o);
        }
    }
    reflection.groups = seen_groups;
    reflection.overrides = seen_overrides.into_values().collect();
    Ok((wgsles, reflection))
}

/// Validate a parsed module and emit WGSL + reflection for it.
fn finalize(module: naga::Module) -> Result<(String, ShaderReflection), String> {
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    let info = validator
        .validate(&module)
        .map_err(|e| format!("naga validation failed: {:?}", e.emit_to_string("shader")))?;

    let mut reflection = ShaderReflection::default();

    let gctx = module.to_ctx();
    for (_handle, var) in module.global_variables.iter() {
        let Some(binding) = var.binding else { continue };
        let ty = &module.types[var.ty].inner;
        // Resolve through arrays (texture/buffer arrays keep element kind).
        let (ty, array_size): (&naga::TypeInner, Option<u32>) = match ty {
            naga::TypeInner::Array { base, size, .. } => {
                let count = match size {
                    naga::ArraySize::Constant(c) => c.get(),
                    _ => 0, // dynamic arrays report 0
                };
                (&module.types[*base].inner, Some(count))
            }
            other => (other, None),
        };
        let kind = match (var.space, ty) {
            (
                naga::AddressSpace::Handle,
                naga::TypeInner::Image {
                    dim,
                    arrayed,
                    class,
                },
            ) => {
                let (sample_type, multisampled) = match class {
                    naga::ImageClass::Sampled { kind, multi } => (
                        match kind {
                            naga::ScalarKind::Float => SampleType::Float,
                            naga::ScalarKind::Uint => SampleType::Uint,
                            naga::ScalarKind::Sint => SampleType::Sint,
                            _ => SampleType::Float,
                        },
                        *multi,
                    ),
                    naga::ImageClass::Depth { multi } => (SampleType::Depth, *multi),
                    naga::ImageClass::Storage { .. } | naga::ImageClass::External => {
                        (SampleType::Float, false)
                    }
                };
                let dimension = match dim {
                    naga::ImageDimension::D1 => TextureDimension::D1,
                    naga::ImageDimension::D2 => TextureDimension::D2,
                    naga::ImageDimension::D3 => TextureDimension::D3,
                    naga::ImageDimension::Cube => TextureDimension::Cube,
                };
                if matches!(class, naga::ImageClass::Storage { .. }) {
                    // Storage image format: naga keeps it in the class; wgpu
                    // needs a concrete format at bind time.
                    BindingKind::StorageTexture {
                        format: None,
                        dimension,
                        arrayed: *arrayed || array_size.is_some(),
                        write_only: var.space == naga::AddressSpace::Handle,
                    }
                } else {
                    BindingKind::Texture {
                        sample_type,
                        dimension,
                        multisampled,
                        arrayed: *arrayed || array_size.is_some(),
                    }
                }
            }
            (naga::AddressSpace::Handle, naga::TypeInner::Sampler { comparison }) => {
                BindingKind::Sampler {
                    comparison: *comparison,
                }
            }
            (naga::AddressSpace::Uniform, _) => {
                let size = ty.size(gctx).max(4) as u64;
                BindingKind::UniformBuffer { min_size: size }
            }
            (naga::AddressSpace::Storage { access }, _) => BindingKind::StorageBuffer {
                read_only: !access.contains(naga::StorageAccess::STORE),
            },
            _ => {
                return Err(format!(
                    "unsupported resource binding (group {}, binding {}) in space {:?}",
                    binding.group, binding.binding, var.space
                ));
            }
        };
        reflection
            .groups
            .entry(binding.group)
            .or_default()
            .insert(binding.binding, kind);
    }

    // Vertex input mask from the vertex entry point's arguments.
    for ep in &module.entry_points {
        if ep.stage == naga::ShaderStage::Vertex {
            for arg in &ep.function.arguments {
                if let Some(naga::Binding::Location { location, .. }) = arg.binding {
                    if location < 64 {
                        reflection.vertex_input_mask |= 1u64 << location;
                    }
                }
            }
        }
        if ep.stage == naga::ShaderStage::Compute {
            reflection.workgroup_size = ep.workgroup_size;
        }
    }

    // Pipeline-overridable constants (SPIR-V specialization constants).
    for (_handle, o) in module.overrides.iter() {
        if let Some(name) = &o.name {
            reflection.overrides.push(OverrideInfo {
                name: name.clone(),
                id: o.id.map(|v| v as u32),
            });
        }
    }

    let wgsl =
        naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())
            .map_err(|e| format!("WGSL emit failed: {:?}", e))?;
    Ok((wgsl, reflection))
}

/// Find the wgpu pipeline-constant value for a Godot specialization constant
/// id by matching WGSL override ids.
pub fn spec_constant_name(reflection: &ShaderReflection, constant_id: u32) -> Option<&str> {
    reflection
        .overrides
        .iter()
        .find(|o| o.id == Some(constant_id))
        .map(|o| o.name.as_str())
}

/// The reserved push-constant bind group index is never reflected: push
/// constants live in `var<immediate>`, not in a bind group. Exposed for
/// assertions during development.
pub fn push_constant_group() -> u32 {
    PUSH_CONSTANT_GROUP
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERT: &[u8] = include_bytes!("../tests/fixtures/vert.spv");
    const FRAG: &[u8] = include_bytes!("../tests/fixtures/frag.spv");
    const COMP: &[u8] = include_bytes!("../tests/fixtures/comp.spv");

    #[test]
    fn vertex_push_constant_and_inputs() {
        let (wgsl, refl) = translate_spirv(VERT).unwrap();
        assert!(
            wgsl.contains("var<immediate>"),
            "push constant must map to var<immediate>\n{}",
            wgsl
        );
        assert!(!wgsl.contains("Position.y = -"), "no Y flip for Vulkan NDC");
        assert_eq!(refl.vertex_input_mask, 0b11, "locations 0 and 1");
        assert!(refl.groups.is_empty(), "vertex has no bind groups");
    }

    #[test]
    fn fragment_reflection() {
        let (wgsl, refl) = translate_spirv(FRAG).unwrap();
        let g1 = refl.groups.get(&1).expect("group 1");
        assert!(matches!(
            g1.get(&0),
            Some(BindingKind::Texture {
                sample_type: SampleType::Float,
                ..
            })
        ));
        assert!(matches!(
            g1.get(&1),
            Some(BindingKind::Sampler { comparison: false })
        ));
        let g0 = refl.groups.get(&0).expect("group 0");
        assert!(matches!(
            g0.get(&0),
            Some(BindingKind::UniformBuffer { .. })
        ));
        let g2 = refl.groups.get(&2).expect("group 2");
        assert!(matches!(
            g2.get(&0),
            Some(BindingKind::StorageBuffer { read_only: false })
        ));
        assert!(wgsl.contains("@fragment"));
    }

    #[test]
    fn compute_workgroup_size() {
        let (_, refl) = translate_spirv(COMP).unwrap();
        assert_eq!(refl.workgroup_size, [8, 4, 1]);
    }

    #[test]
    fn stage_union() {
        let (stages, refl) =
            translate_stages(&[(1 << 0, VERT.to_vec()), (1 << 1, FRAG.to_vec())]).unwrap();
        assert_eq!(stages.len(), 2);
        assert_eq!(refl.vertex_input_mask, 0b11);
        assert!(refl.groups.contains_key(&1));
    }
}
