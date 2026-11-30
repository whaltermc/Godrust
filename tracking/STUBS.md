# RenderingServer implementation status

| Method | Reason | Phase to implement | Status |
|---|---|---|---|
| init | Rust/gdx_init + gfx context | Phase 2 | implemented (calls gdx_init + gdx_gpu_create_context) |
| finish | Rust shutdown + destroy context | Phase 2 | implemented (calls gdx_gpu_destroy_context) |
| has_changed | Rust change tracking | Phase 2 | implemented (tracks canvas_item_store) |
| get_rendering_info | Rust render stats | Phase 2 | implemented (returns canvas item + draw command count) |
| canvas_item_create | Rust canvas item | Phase 2 | implemented (C++ handle layer, ID range 1-9999999) |
| canvas_item_set_parent | Rust hierarchy | Phase 2 | implemented |
| canvas_item_set_default_texture_filter | Rust texture filter | Phase 2 | implemented |
| canvas_item_set_default_texture_repeat | Rust texture repeat | Phase 2 | implemented |
| canvas_item_set_visible | Rust visibility | Phase 2 | implemented |
| canvas_item_set_light_mask | Rust lighting | Phase 2 | implemented |
| canvas_item_set_update_when_visible | Rust visibility | Phase 2 | implemented |
| canvas_item_set_transform | Rust transform | Phase 2 | implemented |
| canvas_item_set_clip | Rust clipping | Phase 2 | implemented |
| canvas_item_set_distance_field_mode | Rust SDF mode | Phase 2 | implemented |
| canvas_item_set_custom_rect | Rust clip rect | Phase 2 | implemented |
| canvas_item_set_modulate | Rust color | Phase 2 | implemented |
| canvas_item_set_self_modulate | Rust color | Phase 2 | implemented |
| canvas_item_set_visibility_layer | Rust layers | Phase 2 | implemented |
| canvas_item_set_draw_behind_parent | Rust draw order | Phase 2 | implemented |
| canvas_item_add_line | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_polyline | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_multiline | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_rect | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_circle | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_texture_rect | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_texture_rect_region | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_msdf_texture_rect_region | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_lcd_texture_rect_region | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_nine_patch | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_primitive | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_polygon | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_triangle_array | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_mesh | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_multimesh | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_particles | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_set_transform | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_clip_ignore | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_animation_slice | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_set_sort_children_by_y | Rust draw order | Phase 2 | implemented |
| canvas_item_set_z_index | Rust z-order | Phase 2 | implemented |
| canvas_item_set_z_as_relative_to_parent | Rust z-order | Phase 2 | implemented |
| canvas_item_set_copy_to_backbuffer | Rust backbuffer | Phase 2 | implemented |
| canvas_item_attach_skeleton | Rust skeleton | Phase 2 | implemented |
| canvas_item_clear | Rust command reset | Phase 2 | implemented |
| canvas_item_set_draw_index | Rust draw order | Phase 2 | implemented |
| canvas_item_set_material | Rust material | Phase 2 | implemented |
| canvas_item_set_use_parent_material | Rust material | Phase 2 | implemented |
| canvas_item_set_visibility_notifier | Rust visibility | Phase 2 | implemented |
| canvas_item_set_canvas_group_mode | Rust canvas group | Phase 2 | implemented |
| texture_2d_create | Rust texture | Phase 2 | implemented (gfx_texture_create + gfx_texture_upload FFI; BC1/BC2/BC3 transcoded to RGBA8 via gdx_io_bc_decode; all other formats converted to RGBA8) |
| texture_2d_layered_create | Rust texture | Phase 2 | implemented (gfx_texture_create + per-layer upload FFI) |
| texture_2d_update | Rust texture | Phase 2 | implemented (gfx_texture_upload FFI; BC transcode + RGBA8 conversion like texture_2d_create) |
| texture_2d_layered_create | Rust texture | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| texture_2d_set_flags | Rust texture | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| texture_2d_set_flags_and_redraw_if_visible | Rust texture | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| texture_2d_set_path | Rust texture | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| texture_2d_set_size_override | Rust texture | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| texture_2d_set_detect_3d_callback | Rust texture | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| texture_2d_replace | Rust texture | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| free | Rust resource cleanup | Phase 2 | implemented (destroys textures/shaders/materials/meshes/instances/cameras, clears canvas commands) |
| try_open_pack (PCK) | Rust PCK parsing + mmap + zero-copy I/O | Phase 1 | implemented (gdx_pck_open_path, gdx_pck_entry_view_at_offset, FileAccessPackRust) |
| get_file (PCK) | Zero-copy entry access via Rust | Phase 1 | implemented (gdx_pck_entry_view_at_offset, no memcpy per file) |
| add_pack (PCK) | Godot core patch for source ordering | Phase 1 | patch: 0558-allow-pack-source-front-insertion.patch
| shader_create | Rust shader | Phase 3 | implemented (valid RID, WGSL shader created in shader_set_code) |
| shader_set_code | Rust shader (Godot->WGSL) | Phase 3 | implemented (direct translation to WGSL via gdx_shader_translate, scene uniform buffer and bind group, render-mode metadata) |
| shader_set_stage_count | Rust shader | Phase 3 | stubbed (not in Godot 4.1.4 API) |
| material_create | Rust material | Phase 2 | implemented (material store, shader linking, pipeline creation) |
| material_set_shader | Rust material | Phase 2 | implemented (links the translated shader, creates the material uniform buffer and the scene/texture bind groups; the pipeline is built by the renderer at draw time with the frame's surface format) |
| material_set_param | Rust material | Phase 2 | implemented (stores material parameters, uploads value uniforms into the material uniform buffer, rebuilds the texture bind group) |
| material_get_param | Rust material | Phase 2 | implemented (returns stored parameter) |
| material_set_render_priority | Rust material | Phase 2 | implemented |
| material_set_next_pass | Rust material | Phase 2 | implemented |
| mesh_create | Rust mesh | Phase 2 | implemented (mesh store) |
| mesh_create_from_surfaces | Rust mesh | Phase 2 | implemented (vertex/index buffer upload via FFI) |
| mesh_add_surface | Rust mesh | Phase 2 | implemented (vertex/index buffer upload via FFI) |
| instance_create | Rust 3D instance | Phase 2 | implemented (instance store) |
| instance_set_base | Rust 3D instance | Phase 2 | implemented |
| instance_set_scenario | Rust 3D instance | Phase 2 | implemented |
| instance_set_layer_mask | Rust 3D instance | Phase 2 | implemented |
| instance_set_transform | Rust 3D instance | Phase 2 | implemented |
| instance_set_visible | Rust 3D instance | Phase 2 | implemented |
| instance_set_custom_aabb | Rust 3D instance | Phase 2 | implemented |
| camera_create | Rust camera | Phase 2 | implemented (camera handle + uniform buffer + view/projection matrices) |
| camera_set_perspective | Rust camera | Phase 2 | implemented (projection matrix computation) |
| camera_set_orthogonal | Rust camera | Phase 2 | implemented (orthographic projection) |
| camera_set_frustum | Rust camera | Phase 2 | implemented (frustum projection) |
| camera_set_transform | Rust camera | Phase 2 | implemented (view matrix from transform) |
| set_boot_image | Rust boot image | Phase 2 | implemented (stores boot image data) |
| set_frame_profiling_enabled | Rust profiling | Phase 2 | implemented (stores profiling flag) |
| is_frame_profiling_enabled | Rust profiling | Phase 2 | stubbed (not in Godot 4.1.4 API) |
| request_frame_drawn_callback | Rust frame callback | Phase 2 | implemented (stores callback) |
| is_low_end | Rust device tier | Phase 2 | implemented (returns false) |
| shader_get_native_source_code | Rust shader | Phase 3 | implemented (returns empty ShaderNativeSourceCode) |
| mesh_get_surface | Rust mesh | Phase 3 | implemented (returns empty SurfaceData) |
| get_maximum_viewport_size | Rust viewport | Phase 2 | implemented (returns 4096x4096) |

## draw() FFI path

`draw()` calls `gdx_gpu_begin_frame(surface_handle)` **every frame** (returns 0
when the surface is occluded/lost — the frame is skipped, not the loop), flushes
accumulated canvas-item draw commands to Rust via `gfx_draw_list_*` FFI (batched
`DrawCmd` PODs, one draw list per frame), executes via `gfx_draw_list_execute()`,
then presents with `gdx_gpu_end_frame()` and fires the frame-drawn callback.

2D commands (cmd_type 0-5) are expanded into shared scratch vertex/index buffers
by the Rust executor. 3D mesh instances use cmd_type == 100 with the v2 `aux`
contract: bits 0..15 = vertex stride in bytes, bit 16 = 32-bit indices;
`bind_group_handle` = per-frame instance-transform storage buffer (64-byte
column-major mat4 per instance, slot in `first_instance`); the executor draws
them with a built-in depth-tested position-only pipeline and
`first_index..first_index+index_count`.

GPU resources (pipelines, textures, buffers) are created on-demand and cached.
A default full-screen canvas pipeline is compiled at init(). Camera uniform
buffers (view + projection) are bound to each draw. Uncaptured wgpu errors are
captured via `Device::on_uncaptured_error` into a log line instead of aborting.

## Why stubs remain

NOT all RenderingServer methods are implemented. The rows above cover the paths
actually exercised by the frame flush (canvas items, textures, shaders,
materials, meshes, instances, cameras, clear color, frame callback). The
remaining ~350 of 476 overrides are still empty no-ops, including: all
`canvas_light_*`, `canvas_occluder_*`, `global_shader_parameter_*`,
`environment_*`, `viewport_*`, SDFGI/voxel GI, particles, multimesh, sky,
fog, reflection probes, and most debug/inspection getters. Godot calls them,
they return defaults, and rendering continues — which is why stock 2D scenes
run, but lighting/occlusion/GI features are silently absent until implemented.

## gdx_io integration

BC-compressed textures (desktop S3TC: DXT1/BC1, DXT3/BC2, DXT5/BC3) are unsupported
on mobile GPUs. `texture_2d_create` and `texture_2d_update` transcode them to RGBA8
via `gdx_io_bc_decode` (Rust) before GPU upload. All other formats are converted to
RGBA8 via Godot's Image conversion, then uploaded.

## Removed Rust subsystems

`gdx_physics`, `gdx_audio` and `gdx_text` were complete and tested on the Rust side
but never wired: Godot's stock GodotPhysics3D, AudioServer (OpenSL driver) and
TextServerAdvanced work unmodified in this fork, so no replacement was justified.
They were removed from the workspace in favor of the stock servers.