# RenderingDeviceWgpu implementation status (STUBS)

The wgpu backend implements Godot's `RenderingDevice` interface
(`servers/rendering/rendering_device.h`, all ~108 pure virtuals) in
`godot/drivers/wgpu_rd/rendering_device_wgpu.cpp`, backed by the Rust
`gdx_ffi` crate. Stock Forward+ and Forward Mobile renderers run on it
unchanged. Limitations are listed here; each is a deliberate wgpu-driven
decision, not an omission.

## Unsupported by wgpu (graceful no-op or error)

| Item | Behaviour | Notes |
|---|---|---|
| `texture_create_from_extension` | returns `RID()` | no external image interop |
| `framebuffer_create_empty` / `framebuffer_format_create_empty` | returns invalid | not used by the stock renderers |
| `create_local_device` | returns `nullptr` | per-viewport devices unsupported |
| `draw_list_begin_split` / `draw_list_switch_to_next_pass_split` with `splits > 1` | `ERR_UNAVAILABLE` | single-pass lists only |
| `get_driver_resource` | returns `0` | no Vulkan handle exposure |
| `texture_get_native_handle` | returns `0` | same |
| Logic ops (`enable_logic_op`) | ignored | wgpu has no framebuffer logic ops |
| Depth range clamp (`enable_depth_range`, min/max) | ignored | wgpu has no viewport depth range |
| Line width (`draw_list_set_line_width`) | recorded, always 1.0 in wgpu | wide lines unsupported |
| Per-face stencil reference / compare / write masks | front face wins | wgpu has a single stencil reference and no masks |
| Tessellation / geometry shaders | rejected at `shader_create` | wgpu has no such stages; Forward+/Mobile do not use them |
| `UNIFORM_TYPE_SAMPLER_WITH_TEXTURE_BUFFER` | rejected in `uniform_set_create` | texel buffers do not exist in wgpu |
| Texel buffers (`TEXTURE_BUFFER` / `IMAGE_BUFFER` uniforms, `texture_buffer_create`) | storage-buffer fallback | shader side binds a `texture_2d<f32>`; texel fetch path is lossy (see PARITY) |
| Non-identity texture swizzles, view format overrides | ignored (warn once) | wgpu has no component swizzle |
| Subgroup limits (`LIMIT_SUBGROUP_*`) | reported as 0 | no subgroup feature exposure |
| VRS limits | reported as 0 | attachment VRS unsupported |
| Multiview (`view_count > 1`) | `ERR` | no texture-2D-array rendering support wired |
| `capture_timestamp` | CPU-time emulation | no GPU timestamp queries |
| Draw command labels | no-op | wgpu 30 lacks portable debug labels here |

## Best-effort mappings

| Godot | wgpu | Caveat |
|---|---|---|
| `SAMPLER_WITH_TEXTURE` uniform (interleaved `[sampler, texture]` ids) | texture at binding N + sampler at N+500 | split by `spirv_split.rs`; re-joined at bind-group build |
| `TEXTURE_BUFFER` / `IMAGE_BUFFER` | storage buffer | shader still expects a texel buffer; effects using them need a follow-up shader patch |
| Multipass framebuffer formats | single pass | stock renderers are single-pass |
| `draw_list_begin` region | full framebuffer pass | screen compositor only uses regions for sub-viewport draws (warn once) |
| `compute_list_dispatch_threads` | dispatch with workgroup size from `gdx_rd_shader_workgroup_size` | last-bound pipeline resolution |
| `shader_compile_binary_from_spirv` / `shader_create_from_bytecode` | custom `GWS1` container of SPIR-V stages | cache key `wgpu-spirv-1` |

## Frame lifecycle

- `prepare_screen_for_drawing()` → `gdx_rd_begin_frame()` (acquire swapchain + create encoder)
- every `draw_list_end` / pass switch → `gdx_rd_draw_list_execute` (one wgpu render pass on the shared encoder)
- `compute_list_end` → `gdx_rd_compute_list_execute`
- `end_frame(true)` → `swap_buffers()` → `gdx_rd_end_frame()` + `gdx_rd_swap_buffers()` (present)
- `submit()` / `sync()` → `gdx_rd_sync()` (device poll)

## Not yet wired (TODO)

- Input attachments inside a pass read the bound texture as a regular
  sampled texture instead of a true subpass input (tile memory read).
- Occlusion/visibility of unsupported features: effects that require
  subgroups or texel buffers will error at pipeline/bind time with a
  `RenderingDeviceWgpu:` log line — file a PARITY row when one appears.
