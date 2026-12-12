# Architecture

## Split
- C++ (Godot, stock 4.1.4): scene tree, scripting, the Forward+/Mobile renderers
  (`servers/rendering/renderer_rd/`, unmodified), ShaderLanguage parser +
  GLSL→SPIR-V compiler, Android platform layer (Java/JNI, input, lifecycle).
- `godot/drivers/wgpu_rd/` (C++, this fork): `RenderingDeviceWgpu` — implements
  the full `RenderingDevice` interface. Keeps RID→resource registries, records
  draw/compute list commands as byte streams, and maps Godot pipeline state
  into the FFI PODs.
- Rust (`rust/gdx_ffi`): the wgpu device. Owns instance/adapter/device/queue,
  the swapchain (via raw-window-handle on the ANativeWindow), textures,
  buffers, samplers, bind groups, pipelines, and pass execution. Ingests the
  SPIR-V produced by Godot's own shader compiler (naga spv-in), splits
  combined sampler bindings, maps Godot DataFormats to wgpu formats, and
  replays recorded command streams.
- `rust/gdx_core`: small shared helpers used by `gdx_ffi`.

## Data flow (render)
1. Forward+/Mobile call `RenderingDevice` methods (stock code, unchanged).
2. `RenderingDeviceWgpu` validates against its registries and either creates
   the resource through the FFI immediately (textures, buffers, pipelines) or
   records a list command (draw/compute lists).
3. Each list end submits one stream: `gdx_rd_draw_list_execute` /
   `gdx_rd_compute_list_execute` → one wgpu render/compute pass on the frame
   encoder.
4. `prepare_screen_for_drawing` acquires the swapchain texture;
   `swap_buffers` submits the encoder and presents.

## Frame lifecycle
- `prepare_screen_for_drawing()` → `gdx_rd_begin_frame()`
- N × (`draw_list_begin` … `draw_list_end`) → N render passes on one encoder
- M × (`compute_list_begin` … `compute_list_end`) → M compute passes
- `end_frame` → `gdx_rd_end_frame()` (submit) + `gdx_rd_swap_buffers()` (present)
- `sync()` → `gdx_rd_sync()` (device poll)

## Shader path
Godot's stock shader compiler emits SPIR-V per stage. The binary container
(`GWS1`, cache key `wgpu-spirv-1`) stores stages verbatim. At
`shader_create`, Rust parses the SPIR-V with naga, splits
`OpTypeSampledImage` bindings into texture-at-N + synthetic sampler-at-N+500,
and reflects vertex inputs, workgroup size and specialization constants.
Bind groups are built at `bind_uniform_set` time from the split layout.

## Threading
Everything runs on Godot's render thread, like the Vulkan driver. wgpu device
operations are serialized by the single `RenderingDeviceWgpu` instance; no
Rust-side render thread exists.

## Ownership
- Rust owns all GPU resources, keyed by u64 ids allocated by the C++ driver.
- `free(RID)` maps to `gdx_rd_free(kind, id)`.
- Command streams are transient C++ memory, borrowed for the duration of the
  execute call only.
