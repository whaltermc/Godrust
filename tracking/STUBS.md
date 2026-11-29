# Stubbed RenderingServer methods

| Method | Reason | Phase to implement | Status |
|---|---|---|---|
| init | Rust/gdx_init call | Phase 2 | stubbed |
| finish | Rust shutdown | Phase 2 | stubbed |
| has_changed | Rust change tracking | Phase 2 | implemented (tracks canvas_item_store) |
| get_rendering_info | Rust render stats | Phase 2 | stubbed |
| canvas_item_create | Rust canvas item | Phase 2 | implemented (C++ handle layer) |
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
| canvas_item_add_primitive | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_polygon | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_msdf_texture_rect_region | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_lcd_texture_rect_region | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_nine_patch | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_triangle_array | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_mesh | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_multimesh | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_particles | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_set_transform | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_clip_ignore | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_animation_slice | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_set_sort_children_by_y | Rust draw order | Phase 2 | implemented |
| canvas_item_set_z_index | Rust z-order | Phase 2 | implemented |
| canvas_item_set_z_as_relative_to_parent | Rust z-order | Phase 2 | implemented |
| canvas_item_set_copy_to_backbuffer | Rust backbuffer | Phase 2 | stubbed |
| canvas_item_attach_skeleton | Rust skeleton | Phase 2 | stubbed |
| canvas_item_clear | Rust command reset | Phase 2 | implemented |
| canvas_item_set_draw_index | Rust draw order | Phase 2 | implemented |
| canvas_item_set_material | Rust material | Phase 2 | implemented |
| canvas_item_set_use_parent_material | Rust material | Phase 2 | implemented |
| canvas_item_set_visibility_notifier | Rust visibility | Phase 2 | stubbed |
| canvas_item_set_canvas_group_mode | Rust canvas group | Phase 2 | stubbed |
| texture_2d_create | Rust texture | Phase 2 | stubbed |
| texture_2d_layered_create | Rust texture | Phase 2 | stubbed |
| texture_2d_update | Rust texture | Phase 2 | stubbed |
| texture_2d_set_flags | Rust texture | Phase 2 | stubbed |
| texture_2d_set_flags_and_redraw_if_visible | Rust texture | Phase 2 | stubbed |
| texture_2d_set_path | Rust texture | Phase 2 | stubbed |
| texture_2d_set_size_override | Rust texture | Phase 2 | stubbed |
| texture_2d_set_detect_3d_callback | Rust texture | Phase 2 | stubbed |
| texture_2d_replace | Rust texture | Phase 2 | stubbed |
| free_rid | Rust resource cleanup | Phase 2 | stubbed |
| shader_create | Rust shader | Phase 3 | stubbed |
| shader_set_code | Rust shader (GLSL->WGSL) | Phase 3 | stubbed |
| shader_set_stage_count | Rust shader | Phase 3 | stubbed |
| set_boot_image | Rust boot image | Phase 2 | stubbed |
| set_frame_profiling_enabled | Rust profiling | Phase 2 | stubbed |
| is_frame_profiling_enabled | Rust profiling | Phase 2 | stubbed |
| request_frame_drawn_callback | Rust frame callback | Phase 2 | stubbed |
| is_low_end | Rust device tier | Phase 2 | stubbed |

# draw() FFI path

`draw()` flushes accumulated canvas-item draw commands to Rust via `gfx_draw_list_*`
FFI (batched `DrawCmd` PODs, one draw list per frame). GPU resources
(pipelines, textures, vertex/index buffers) are placeholders until the
canvas-item renderer pipeline is added in Phase 2 vertical slice.

# Why stubs remain

Stubs exist because the **Rust-side FFI consumer does not exist yet**. The C++
side stores all canvas-item properties and draw commands in POD structs, and
`draw()` flushes them to Rust via batched `gfx_draw_list_*` FCI calls. However:

1. **No Rust renderer pipeline** consumes the draw list commands yet (no
   pipeline creation, vertex/index buffer upload, or draw execution).
2. **No texture FFI** exists for `texture_2d_create` / `texture_2d_update`
   (image decoding FFI exists (`gdx_io_png_decode`, etc.) but GPU upload does
   not).
3. **No shader FFI** exists for `shader_create` / `shader_set_code` (Phase 3).

To eliminate stubs, implement the Rust-side consumer for each FFI function,
then remove the C++ stub body. Until then, stubs store data on the C++ side
so Godot's scene tree can reference valid RIDs without crashing.