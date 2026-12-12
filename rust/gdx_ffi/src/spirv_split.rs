//! SPIR-V transform: split combined image-sampler variables.
//!
//! glslang emits `uniform sampler2D` as a single global whose type is
//! `OpTypeSampledImage` (a "combined image sampler"). naga's SPIR-V frontend
//! cannot ingest globals of that type (`invalid id` on the load result), so
//! this module rewrites the binary before translation:
//!
//! 1. each combined-sampler global becomes a plain `OpTypeImage` variable
//!    (same id, same `@group/@binding`);
//! 2. a synthetic `OpTypeSampler` global is added at the same set and
//!    binding + [`SAMPLER_BINDING_OFFSET`], with matching decorations;
//! 3. every `OpLoad` of a combined variable keeps its result id but now
//!    yields the image;
//! 4. every sampling instruction reading such a load gets
//!    `OpLoad sampler; OpSampledImage` inserted before it and its image
//!    operand redirected to the couple.
//!
//! The C++ uniform-set side mirrors the offset: a
//! `UNIFORM_TYPE_COMBINED_IMAGE_SAMPLER` entry supplies the texture at the
//! declared binding and the sampler at binding + 500.

/// Binding offset assigned to synthetic samplers. The wgpu default
/// `max_bindings_per_bind_group` is 1000 and Godot uses < 100 bindings per
/// set, so 500 cannot collide.
pub const SAMPLER_BINDING_OFFSET: u32 = 500;

const OP_TYPE_IMAGE: u16 = 25;
const OP_TYPE_SAMPLER: u16 = 26;
const OP_TYPE_SAMPLED_IMAGE: u16 = 27;
const OP_TYPE_POINTER: u16 = 32;
const OP_TYPE_FUNCTION: u16 = 33;
#[allow(dead_code)]
const OP_FUNCTION: u16 = 54;
#[allow(dead_code)]
const OP_FUNCTION_END: u16 = 56;
const OP_VARIABLE: u16 = 59;
const OP_LOAD: u16 = 61;
const OP_DECORATE: u16 = 71;
const OP_SAMPLED_IMAGE: u16 = 86;

const OP_IMAGE_SAMPLE_IMPLICIT_LOD: u16 = 87;
const OP_IMAGE_SAMPLE_EXPLICIT_LOD: u16 = 88;
const OP_IMAGE_SAMPLE_DREF_IMPLICIT_LOD: u16 = 89;
const OP_IMAGE_SAMPLE_DREF_EXPLICIT_LOD: u16 = 90;
const OP_IMAGE_SAMPLE_PROJ_IMPLICIT_LOD: u16 = 91;
const OP_IMAGE_SAMPLE_PROJ_EXPLICIT_LOD: u16 = 92;
const OP_IMAGE_SAMPLE_PROJ_DREF_IMPLICIT_LOD: u16 = 93;
const OP_IMAGE_SAMPLE_PROJ_DREF_EXPLICIT_LOD: u16 = 94;
const OP_IMAGE_GATHER: u16 = 95;
const OP_IMAGE_DREF_GATHER: u16 = 96;

const SAMPLING_OPS: &[u16] = &[
    OP_IMAGE_SAMPLE_IMPLICIT_LOD,
    OP_IMAGE_SAMPLE_EXPLICIT_LOD,
    OP_IMAGE_SAMPLE_DREF_IMPLICIT_LOD,
    OP_IMAGE_SAMPLE_DREF_EXPLICIT_LOD,
    OP_IMAGE_SAMPLE_PROJ_IMPLICIT_LOD,
    OP_IMAGE_SAMPLE_PROJ_EXPLICIT_LOD,
    OP_IMAGE_SAMPLE_PROJ_DREF_IMPLICIT_LOD,
    OP_IMAGE_SAMPLE_PROJ_DREF_EXPLICIT_LOD,
    OP_IMAGE_GATHER,
    OP_IMAGE_DREF_GATHER,
];

const DECORATION_DESCRIPTOR_SET: u32 = 34;
const DECORATION_BINDING: u32 = 33;
const STORAGE_UNIFORM_CONSTANT: u32 = 0;

#[derive(Clone)]
struct Inst {
    op: u16,
    words: Vec<u32>,
}

fn split_words(data: &[u8]) -> Result<(u32, Vec<Inst>), String> {
    if data.len() < 20 || !data.len().is_multiple_of(4) {
        return Err("not a SPIR-V module".into());
    }
    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    if magic != 0x0723_0203 {
        return Err("bad SPIR-V magic".into());
    }
    let bound = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
    let mut insts = Vec::new();
    let mut pos = 20;
    while pos < data.len() {
        let header = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        let wc = (header >> 16) as usize;
        if wc == 0 || pos + wc * 4 > data.len() {
            return Err("truncated instruction".into());
        }
        let op = (header & 0xFFFF) as u16;
        let mut words = Vec::with_capacity(wc - 1);
        for w in 0..wc - 1 {
            let o = pos + 4 + w * 4;
            words.push(u32::from_le_bytes([
                data[o],
                data[o + 1],
                data[o + 2],
                data[o + 3],
            ]));
        }
        insts.push(Inst { op, words });
        pos += wc * 4;
    }
    Ok((bound, insts))
}

/// Index just after the last `OpDecorate` targeting `target_id`.
#[allow(dead_code)]
fn last_decoration_of(insts: &[Inst], target_id: u32) -> usize {
    let mut pos = insts
        .iter()
        .position(|i| i.op == OP_VARIABLE && i.words.len() >= 2 && i.words[1] == target_id)
        .unwrap_or(insts.len());
    for (i, inst) in insts.iter().enumerate() {
        if i >= pos {
            break;
        }
        if inst.op == OP_DECORATE && !inst.words.is_empty() && inst.words[0] == target_id {
            pos = i + 1;
        }
    }
    pos
}

fn pack_words(bound: u32, insts: &[Inst]) -> Vec<u8> {
    let mut out = Vec::with_capacity(20 + insts.len() * 8);
    for w in [0x0723_0203u32, 0x0001_0300, 0, bound, 0] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    for inst in insts {
        let wc = inst.words.len() as u32 + 1;
        out.extend_from_slice(&((wc << 16) | inst.op as u32).to_le_bytes());
        for &w in &inst.words {
            out.extend_from_slice(&w.to_le_bytes());
        }
    }
    out
}

/// A combined-sampler global discovered during the scan.
#[derive(Clone, Copy)]
struct CombinedVar {
    var_id: u32,
    image_type: u32,
    sampled_image_type: u32,
    set: Option<u32>,
    binding: Option<u32>,
}

struct Scan {
    /// sampled-image type id -> image type id
    sampled_image_types: std::collections::HashMap<u32, u32>,
    /// pointer type id -> (storage class, pointee type id)
    pointer_types: std::collections::HashMap<u32, (u32, u32)>,
    combined_vars: Vec<CombinedVar>,
    /// load result id -> (combined var id, sampled-image type id)
    combined_loads: std::collections::HashMap<u32, (u32, u32)>,
    has_sampler_type: bool,
    /// Highest *id-like* word seen (result ids only; literals excluded).
    max_id_min: u32,
}

fn scan(insts: &[Inst]) -> Scan {
    let mut s = Scan {
        sampled_image_types: std::collections::HashMap::new(),
        pointer_types: std::collections::HashMap::new(),
        combined_vars: Vec::new(),
        combined_loads: std::collections::HashMap::new(),
        has_sampler_type: false,
        max_id_min: 1,
    };
    for inst in insts {
        match inst.op {
            OP_TYPE_IMAGE
            | OP_TYPE_SAMPLER
            | OP_TYPE_SAMPLED_IMAGE
            | OP_TYPE_POINTER
            | OP_TYPE_FUNCTION
            | OP_VARIABLE
            | OP_LOAD
            | OP_SAMPLED_IMAGE => {
                if let Some(&result) = inst.words.first() {
                    s.max_id_min = s.max_id_min.max(result + 1);
                }
            }
            _ => {}
        }
        match inst.op {
            OP_TYPE_SAMPLER => s.has_sampler_type = true,
            OP_TYPE_SAMPLED_IMAGE => {
                s.sampled_image_types.insert(inst.words[0], inst.words[1]);
            }
            OP_TYPE_POINTER => {
                s.pointer_types
                    .insert(inst.words[0], (inst.words[1], inst.words[2]));
            }
            _ => {}
        }
    }
    for inst in insts {
        match inst.op {
            OP_VARIABLE => {
                if inst.words.len() >= 3 && inst.words[2] == STORAGE_UNIFORM_CONSTANT {
                    if let Some((_, pointee)) = s.pointer_types.get(&inst.words[0]).copied() {
                        if let Some(&image_type) = s.sampled_image_types.get(&pointee) {
                            s.combined_vars.push(CombinedVar {
                                var_id: inst.words[1],
                                image_type,
                                sampled_image_type: pointee,
                                set: None,
                                binding: None,
                            });
                        }
                    }
                }
            }
            OP_LOAD if inst.words.len() >= 3 => {
                if let Some(var) = s
                    .combined_vars
                    .iter()
                    .find(|v| v.var_id == inst.words[2])
                    .copied()
                {
                    s.combined_loads
                        .insert(inst.words[1], (var.var_id, var.sampled_image_type));
                }
            }
            _ => {}
        }
    }
    for inst in insts {
        if inst.op == OP_DECORATE && inst.words.len() >= 3 {
            if let Some(var) = s
                .combined_vars
                .iter_mut()
                .find(|v| v.var_id == inst.words[0])
            {
                match inst.words[1] {
                    DECORATION_DESCRIPTOR_SET => var.set = Some(inst.words[2]),
                    DECORATION_BINDING => var.binding = Some(inst.words[2]),
                    _ => {}
                }
            }
        }
    }
    s
}

/// Apply the combined-sampler split. Modules without combined globals pass
/// through unchanged (idempotent).
#[allow(clippy::collapsible_match)]
pub fn split_combined_samplers(spirv: &[u8]) -> Result<Vec<u8>, String> {
    let (bound, insts) = split_words(spirv)?;
    let s = scan(&insts);
    if s.combined_vars.is_empty() {
        return Ok(spirv.to_vec());
    }

    struct IdAlloc(u32);
    impl IdAlloc {
        fn next(&mut self) -> u32 {
            let id = self.0;
            self.0 += 1;
            id
        }
    }
    let mut ids = IdAlloc(bound.max(s.max_id_min));

    // OpTypeSampler: existing or synthetic.
    let sampler_type = match insts.iter().find(|i| i.op == OP_TYPE_SAMPLER) {
        Some(i) => i.words[0],
        None => ids.next(),
    };
    let need_sampler_type_decl = !s.has_sampler_type;

    // Collect needed pointer types: (pointee -> ptr id), synthetic only when
    // no existing pointer covers the pair.
    let mut ptr_map: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for inst in &insts {
        if inst.op == OP_TYPE_POINTER && inst.words[1] == STORAGE_UNIFORM_CONSTANT {
            ptr_map.insert(inst.words[2], inst.words[0]);
        }
    }
    let mut new_type_decls: std::collections::HashMap<u32, Inst> = std::collections::HashMap::new();
    if need_sampler_type_decl {
        new_type_decls.insert(
            sampler_type,
            Inst {
                op: OP_TYPE_SAMPLER,
                words: vec![sampler_type],
            },
        );
    }
    let mut ptr_of = |pointee: u32, ids: &mut IdAlloc| -> u32 {
        if let Some(&id) = ptr_map.get(&pointee) {
            return id;
        }
        let id = ids.next();
        ptr_map.insert(pointee, id);
        new_type_decls.insert(
            id,
            Inst {
                op: OP_TYPE_POINTER,
                words: vec![id, STORAGE_UNIFORM_CONSTANT, pointee],
            },
        );
        id
    };

    // Synthetic sampler variable per combined variable.
    let mut var_to_sampler: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for var in &s.combined_vars {
        var_to_sampler.insert(var.var_id, ids.next());
    }
    let sampler_ptr = ptr_of(sampler_type, &mut ids);
    let image_ptrs: std::collections::HashMap<u32, u32> = s
        .combined_vars
        .iter()
        .map(|v| (v.var_id, ptr_of(v.image_type, &mut ids)))
        .collect();

    // Single rebuild pass. New type declarations are emitted immediately
    // before their first use; synthetic sampler decorations join the
    // annotations section right after the combined variable's decorations
    // (forward references in annotations are legal and standard practice).
    let mut out: Vec<Inst> = Vec::with_capacity(insts.len() + 2 * s.combined_vars.len() + 8);
    let mut emitted_types: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut pending_decorations: Vec<Inst> = Vec::new();
    let mut i = 0;
    while i < insts.len() {
        let inst = &insts[i];
        if inst.op == OP_DECORATE && !inst.words.is_empty() {
            out.push(inst.clone());
            if let Some(var) = s.combined_vars.iter().find(|v| v.var_id == inst.words[0]) {
                if inst.words.len() >= 3 && inst.words[1] == DECORATION_DESCRIPTOR_SET {
                    // after this var's last set/binding decoration pair, add
                    // the synthetic sampler's decorations; the binding
                    // decoration (same var) follows right after the set one
                    let samp_var = var_to_sampler[&var.var_id];
                    pending_decorations.push(Inst {
                        op: OP_DECORATE,
                        words: vec![samp_var, DECORATION_DESCRIPTOR_SET, var.set.unwrap_or(0)],
                    });
                    pending_decorations.push(Inst {
                        op: OP_DECORATE,
                        words: vec![
                            samp_var,
                            DECORATION_BINDING,
                            var.binding.unwrap_or(0) + SAMPLER_BINDING_OFFSET,
                        ],
                    });
                }
            }
            i += 1;
            continue;
        }
        if !pending_decorations.is_empty() {
            // flush before the next non-decoration instruction
            out.append(&mut pending_decorations);
        }
        if inst.op == OP_VARIABLE && inst.words.len() >= 3 {
            if let Some(var) = s
                .combined_vars
                .iter()
                .find(|v| v.var_id == inst.words[1])
                .copied()
            {
                // emit the image pointer type declaration if synthetic
                let img_ptr = image_ptrs[&var.var_id];
                if new_type_decls.contains_key(&img_ptr) && !emitted_types.contains(&img_ptr) {
                    out.push(new_type_decls[&img_ptr].clone());
                    emitted_types.insert(img_ptr);
                }
                // rewritten variable: image pointer instead of sampled-image
                let mut rewritten = inst.clone();
                rewritten.words[0] = img_ptr;
                out.push(rewritten);
                // synthetic sampler variable (sampler type decl first, its
                // pointer type needs it)
                if need_sampler_type_decl && !emitted_types.contains(&sampler_type) {
                    out.push(new_type_decls[&sampler_type].clone());
                    emitted_types.insert(sampler_type);
                }
                if new_type_decls.contains_key(&sampler_ptr)
                    && !emitted_types.contains(&sampler_ptr)
                {
                    out.push(new_type_decls[&sampler_ptr].clone());
                    emitted_types.insert(sampler_ptr);
                }
                out.push(Inst {
                    op: OP_VARIABLE,
                    words: vec![
                        sampler_ptr,
                        var_to_sampler[&var.var_id],
                        STORAGE_UNIFORM_CONSTANT,
                    ],
                });
                i += 1;
                continue;
            }
        }
        out.push(inst.clone());
        i += 1;
    }

    // Rewrite loads of combined variables: result type becomes image type.
    for inst in out.iter_mut() {
        if inst.op == OP_LOAD && inst.words.len() >= 3 {
            if let Some(&(var_id, _)) = s.combined_loads.get(&inst.words[1]) {
                if let Some(var) = s.combined_vars.iter().find(|v| v.var_id == var_id) {
                    inst.words[0] = var.image_type;
                }
            }
        }
    }

    // Sampling instructions: insert sampler load + OpSampledImage before the
    // first use of each combined load result, redirect the image operand.
    let mut couples: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut i = 0;
    while i < out.len() {
        let is_sampling = SAMPLING_OPS.contains(&out[i].op) && out[i].words.len() >= 3;
        if !is_sampling {
            i += 1;
            continue;
        }
        let image_operand = out[i].words[2];
        let Some((var_id, sampled_ty)) = s.combined_loads.get(&image_operand).copied() else {
            i += 1;
            continue;
        };
        let couple = if let Some(&c) = couples.get(&image_operand) {
            c
        } else {
            let Some(&samp_var) = var_to_sampler.get(&var_id) else {
                return Err(format!("no synthetic sampler for variable {}", var_id));
            };
            let samp_load = ids.next();
            let couple_id = ids.next();
            let block = [
                Inst {
                    op: OP_LOAD,
                    words: vec![sampler_type, samp_load, samp_var],
                },
                Inst {
                    op: OP_SAMPLED_IMAGE,
                    words: vec![sampled_ty, couple_id, image_operand, samp_load],
                },
            ];
            let tail = out.split_off(i);
            out.extend(block);
            out.extend(tail);
            couples.insert(image_operand, couple_id);
            i += 2;
            couple_id
        };
        out[i].words[2] = couple;
        i += 1;
    }

    Ok(pack_words(ids.0.max(bound), &out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shader::{translate_spirv, BindingKind, SampleType};

    const COMB: &[u8] = include_bytes!("../tests/fixtures/comb.spv");

    #[test]
    fn split_enables_naga_parse_and_reflection() {
        let split = split_combined_samplers(COMB).unwrap();
        let (wgsl, refl) = translate_spirv(&split).unwrap();
        let g1 = refl.groups.get(&1).expect("group 1 reflected");
        let texture = g1.get(&3);
        let sampler = g1.get(&(3 + SAMPLER_BINDING_OFFSET));
        assert!(
            matches!(
                texture,
                Some(BindingKind::Texture {
                    sample_type: SampleType::Float,
                    ..
                })
            ),
            "texture at binding 3, got {:?}",
            texture
        );
        assert!(
            matches!(sampler, Some(BindingKind::Sampler { comparison: false })),
            "synthetic sampler at binding {}+{}, got {:?}",
            3,
            SAMPLER_BINDING_OFFSET,
            sampler
        );
        assert!(wgsl.contains("@fragment"));
        assert!(wgsl.contains("textureSample"));
    }

    #[test]
    fn dump_split_debug() {
        let split = split_combined_samplers(COMB).unwrap();
        if std::env::var("GDX_DUMP").is_ok() {
            std::fs::write("/tmp/comb_split.spv", &split).unwrap();
        }
    }

    #[test]
    fn idempotent_on_plain_module() {
        let plain = include_bytes!("../tests/fixtures/frag.spv");
        assert_eq!(split_combined_samplers(plain).unwrap(), plain.to_vec());
    }
}
