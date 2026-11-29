# Stubbed RenderingServer methods

| Method | Reason | Phase to implement | Status |
|---|---|---|---|
| init | Rust/gdx_init call | Phase 2 | stubbed |
| finish | Rust shutdown | Phase 2 | stubbed |
| has_changed | Rust change tracking | Phase 2 | implemented (tracks canvas_item_store) |
| get_rendering_info | Rust render stats | Phase 2 | stubbed |
| canvas_item_create | Rust canvas item | Phase 2 | implemented (C++ handle layer) |
| canvas_item_add_texture_rect | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_texture_rect_region | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_line | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_polyline | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_multiline | Rust 2D rendering | Phase 2 | implemented (C++ POD storage, FFI flush via draw()) |
| canvas_item_add_colored_polygon | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_mesh | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_multi_mesh | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_particles | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_light | Rust 2D lighting | Phase 2 | stubbed |
| canvas_item_set_transform | Rust transform | Phase 2 | implemented |
| canvas_item_set_modulate | Rust color | Phase 2 | implemented |
| canvas_item_set_modulate_self | Rust color | Phase 2 | implemented |
| canvas_item_set_clip | Rust clipping | Phase 2 | implemented |
| canvas_item_set_clip_rect | Rust clipping | Phase 2 | implemented (as set_custom_rect) |
| canvas_item_set_draw_index | Rust draw order | Phase 2 | implemented |
| canvas_item_set_parent | Rust hierarchy | Phase 2 | implemented |
| canvas_item_set_z | Rust z-order | Phase 2 | implemented (as set_z_index) |
| canvas_item_set_visible | Rust visibility | Phase 2 | implemented |
| canvas_item_set_use_parent_material | Rust material | Phase 2 | implemented |
| canvas_item_set_notify_transform | Rust transform | Phase 2 | stubbed |
| canvas_item_set_notify_local_transform | Rust transform | Phase 2 | stubbed |
| canvas_item_set_override_modulate | Rust color | Phase 2 | stubbed |
| canvas_item_set_override_modulate_enable | Rust color | Phase 2 | stubbed |
| canvas_item_set_custom_fog | Rust fog | Phase 2 | stubbed |
| canvas_item_set_custom_fog_color | Rust fog | Phase 2 | stubbed |
| canvas_item_set_light_mask | Rust lighting | Phase 2 | implemented |
| canvas_item_set_z_relative | Rust z-order | Phase 2 | implemented |
| canvas_item_set_z_index_is_relative | Rust z-order | Phase 2 | implemented |
| canvas_item_set_editable_instance | Rust editing | Phase 2 | stubbed |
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
