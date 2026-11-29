# Stubbed RenderingServer methods

| Method | Reason | Phase to implement | Status |
|---|---|---|---|
| init | Rust/gdx_init + gfx context | Phase 2 | implemented (calls gdx_init + gdx_gpu_create_context) |
| finish | Rust shutdown + destroy context | Phase 2 | implemented (calls gdx_gpu_destroy_context) |
| has_changed | Rust change tracking | Phase 2 | implemented (tracks canvas_item_store) |
| get_rendering_info | Rust render stats | Phase 2 | stubbed |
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
| texture_2d_create | Rust texture | Phase 2 | implemented (gfx_texture_create + gfx_texture_upload FFI) |
| texture_2d_layered_create | Rust texture | Phase 2 | stubbed |
| texture_2d_update | Rust texture | Phase 2 | implemented (gfx_texture_upload FFI) |
| texture_2d_set_flags | Rust texture | Phase 2 | stubbed |
| texture_2d_set_flags_and_redraw_if_visible | Rust texture | Phase 2 | stubbed |
| texture_2d_set_path | Rust texture | Phase 2 | stubbed |
| texture_2d_set_size_override | Rust texture | Phase 2 | stubbed |
| texture_2d_set_detect_3d_callback | Rust texture | Phase 2 | stubbed |
| texture_2d_replace | Rust texture | Phase 2 | stubbed |
| free | Rust resource cleanup | Phase 2 | implemented (destroys textures/shaders/materials/meshes/instances, clears canvas commands) |
| shader_create | Rust shader | Phase 3 | implemented (valid RID, WGSL shader created in shader_set_code) |
| shader_set_code | Rust shader (GLSL->WGSL) | Phase 3 | implemented (vertex+fragment stage tracking, gfx_shader_convert + gfx_shader_create FFI) |
| shader_set_stage_count | Rust shader | Phase 3 | stubbed |
| material_create | Rust material | Phase 2 | implemented (material store, shader linking, pipeline creation) |
| material_set_shader | Rust material | Phase 2 | implemented (links shader, creates pipeline from stages) |
| material_set_param | Rust material | Phase 2 | implemented (stores material parameters) |
| material_get_param | Rust material | Phase 2 | stubbed |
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
| set_boot_image | Rust boot image | Phase 2 | stubbed |
| set_frame_profiling_enabled | Rust profiling | Phase 2 | stubbed |
| is_frame_profiling_enabled | Rust profiling | Phase 2 | stubbed |
| request_frame_drawn_callback | Rust frame callback | Phase 2 | stubbed |
| is_low_end | Rust device tier | Phase 2 | stubbed |

# draw() FFI path

`draw()` flushes accumulated canvas-item draw commands to Rust via `gfx_draw_list_*`
FFI (batched `DrawCmd` PODs, one draw list per frame). The draw list is executed
via `gfx_draw_list_execute()` which creates a wgpu render pipeline, uploads vertex
data, records draw calls, and submits to the queue. `begin_frame()`/`end_frame()`
handle surface acquire/present.

GPU resources (pipelines, textures, vertex/index buffers) are created on-demand
via pipeline cache keyed by (shader_handle, surface_format). A default full-screen
triangle canvas shader is compiled at init().

# Why stubs remain

Remaining stubs need Rust-side FFI consumers that don't exist yet:

1. **Texture updates** (`texture_2d_set_flags`, `texture_2d_set_path`, etc.) — need
   additional `gfx_texture_*` calls and format conversion from Godot `Image::Format`.
2. **Shader stage count** (`shader_set_stage_count`) — Godot shader language → WGSL
   conversion happens in `gdx_shader` (Phase 3), no C++-side consumer yet.
3. **Material get_param** (`material_get_param`) — needs material parameter storage.
4. **Mesh getters** (`mesh_get_surface`, `mesh_get_blend_shape_count`, etc.) — need
   mesh data storage and retrieval.
5. **Profiling/callbacks** — need Rust-side implementation.
6. **Canvas lights** — canvas_item lighting not yet implemented in wgpu.
7. **Per-texture bind groups** — bind groups are now created per texture with camera
   uniforms, but texture view management for mipmaps/arrays is Phase 3.

To eliminate a stub, implement the Rust-side FFI consumer, then remove the C++
stub body. Canvas-item methods store data in POD structs and flush via batched
`gfx_draw_list_*` FCI calls, so they work without a Rust renderer pipeline —
they just don't produce visible output yet.