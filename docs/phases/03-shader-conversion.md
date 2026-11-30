# Phase 3: Shader conversion

Godot Shader Language (`.gdshader`) is translated **directly to WGSL** in one
stage. There is no intermediate Vulkan GLSL and no SPIR-V round trip: the
translator parses Godot's shader language, emits WGSL and validates it with
naga under the capabilities of the target device.

## Pipeline

```
.gdshader source
  -> gdx_shader::lang::lexer     tokens
  -> gdx_shader::lang::parser    AST (uniforms, varyings, functions, statements)
  -> gdx_shader::lang::emit      WGSL module + binding/render-mode metadata
  -> naga (wgsl-in + validate)    module validated under the device caps
  -> gdx_gpu                     shader module, pipeline, bind groups
```

## Binding contract

| Group | Binding | Contents |
|-------|---------|----------|
| 0 | 0 | `SceneUniforms` (768 bytes, std140): view, projection, model, instance, canvas transform, screen size, instance id, time |
| 1 | 0 | `MaterialUniforms`: the shader's value uniforms, std140 layout |
| 2 | 2*i / 2*i+1 | material textures and their samplers; `canvas_texture` is reserved as the first entry |

Bind group layouts are created once per shader and shared by every pipeline of
that shader, so the bind groups the host creates match the pipeline layout
object-for-object (wgpu compares layouts by identity).

## Render modes

`render_mode` flags become pipeline state, matching Godot's own RD canvas
renderer: `blend_mix` (`src_alpha / one_minus_src_alpha` for color, `one /
one_minus_src_alpha` for alpha), `blend_add`, `blend_sub` (reverse subtract),
`blend_mul` (`dst / zero`), `blend_premul_alpha`, `blend_disabled`, plus the
depth modes (`depth_test_disabled`, `depth_draw_always`, `depth_draw_never`)
and the cull modes (`cull_front`, `cull_disabled`).

## Vertex layout

`canvas_item` shaders take the vertex data as separate entry point parameters:
`@location(0) vertex: vec2<f32>`, `@location(1) color: vec4<f32>`,
`@location(2) uv: vec2<f32>` — the tight 32-byte layout the 2D renderer
already produces.

## Checklist

- [x] Read `servers/rendering/shader_language.*`, `servers/rendering/shader_compiler.*`, `scene/resources/visual_shader.*`
- [x] Translate Godot Shader Language directly to WGSL (no Vulkan GLSL, no SPIR-V)
- [x] Map built-ins, hint_* uniforms, varyings and render_mode flags to bindings and pipeline state
- [x] Per-device capability handling: the generated WGSL is validated with naga under the adapter's capabilities
- [x] Disk cache of WGSL keyed by source hash + engine version
- [ ] VisualShader: generate code first, then the same pipeline
- [ ] Async pipeline compilation and warm-up; no frame hitches
- [x] Errors reported with original file and line
- [ ] Test corpus: canvas_item, spatial, particles, sky, fog (add real game shaders)
- [ ] Compute shaders mapped to WGSL compute where Godot uses them

## Known gaps

- `POINT_SIZE` is a constant `1.0` in `canvas_item` shaders instead of a
  vertex input.
- The `spatial` vertex layout (normal, tangent, binormal, uv2) is emitted but
  the 3D mesh path does not feed it yet.
- `depth_draw_opaque` writes depth for every fragment; per-fragment depth
  writes are not expressible in WebGPU.
- Multiply blending uses the core WebGPU factors (`dst / zero`), which is the
  same result Godot's Vulkan backend produces.
