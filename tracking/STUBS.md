# Stubbed RenderingServer methods

| Method | Reason | Phase to implement | Status |
|---|---|---|---|
| init | Rust/gdx_init call | Phase 2 | stubbed |
| finish | Rust shutdown | Phase 2 | stubbed |
| has_changed | Rust change tracking | Phase 2 | stubbed |
| get_rendering_info | Rust render stats | Phase 2 | stubbed |
| canvas_item_create | Rust canvas item | Phase 2 | implemented (C++ handle layer, FFI pending) |
| canvas_item_add_texture_rect | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_texture_rect_region | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_line | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_polyline | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_colored_polygon | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_mesh | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_multi_mesh | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_particles | Rust 2D rendering | Phase 2 | stubbed |
| canvas_item_add_light | Rust 2D lighting | Phase 2 | stubbed |
| canvas_item_set_transform | Rust transform | Phase 2 | stubbed |
| canvas_item_set_modulate | Rust color | Phase 2 | stubbed |
| canvas_item_set_modulate_self | Rust color | Phase 2 | stubbed |
| canvas_item_set_clip | Rust clipping | Phase 2 | stubbed |
| canvas_item_set_clip_rect | Rust clipping | Phase 2 | stubbed |
| canvas_item_set_draw_index | Rust draw order | Phase 2 | stubbed |
| canvas_item_set_parent | Rust hierarchy | Phase 2 | stubbed |
| canvas_item_set_z | Rust z-order | Phase 2 | stubbed |
| canvas_item_set_visible | Rust visibility | Phase 2 | stubbed |
| canvas_item_set_use_parent_material | Rust material | Phase 2 | stubbed |
| canvas_item_set_notify_transform | Rust transform | Phase 2 | stubbed |
| canvas_item_set_notify_local_transform | Rust transform | Phase 2 | stubbed |
| canvas_item_set_override_modulate | Rust color | Phase 2 | stubbed |
| canvas_item_set_override_modulate_enable | Rust color | Phase 2 | stubbed |
| canvas_item_set_custom_fog | Rust fog | Phase 2 | stubbed |
| canvas_item_set_custom_fog_color | Rust fog | Phase 2 | stubbed |
| canvas_item_set_light_mask | Rust lighting | Phase 2 | stubbed |
| canvas_item_set_z_relative | Rust z-order | Phase 2 | stubbed |
| canvas_item_set_z_index_is_relative | Rust z-order | Phase 2 | stubbed |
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

# Phase 5 Rust subsystems (implemented, not yet wired into engine servers)

Rust-side implementations exist with full FFI + tests; the engine-facing
C++ servers (AudioServer, TextServer, PhysicsServer/NavigationServer) still
use stock Godot implementations. Wiring those in is Phase 6 cleanup work.

| Subsystem | Crate | FFI functions | Status |
|---|---|---|---|
| Navmesh + A* pathfinding | gdx_physics | gfx_navmesh_* (8) | done (Rust), engine unwired |
| Crowd avoidance (VO sampling, agent-agent) | gdx_physics | gfx_nav_avoid_* (8) | done (Rust; no line obstacles), engine unwired |
| BVH broadphase + raycasts | gdx_physics | gfx_bvh_* (7) | done (Rust; no rebalancing yet), engine unwired |
| Rigid-body world (spheres + planes, impulse solver) | gdx_physics | gfx_pworld_* (7) | done (Rust; boxes/rotation/joints not started), engine unwired |
| Audio mixer (buffers/channels/mix) | gdx_audio | gfx_audio_* (14) | done (Rust), engine unwired |
| Text shaping (rustybuzz) | gdx_text | gfx_text_shape/metrics | done (Rust), engine unwired |
| Glyph rasterize (swash) | gdx_text | gfx_text_glyph_rasterize | done (Rust), engine unwired |
| Glyph atlas (shelf pack + cache) | gdx_text | gfx_text_atlas_* (7) | done (Rust), engine unwired |
| Scene2D batch transform propagation | gdx_core | gfx_scene2d_* (8) | done (Rust; Godot-parity mul, dirty-subtree walks), engine unwired |

# Known gaps (pure-Rust host constraints)

| Item | Reason |
|---|---|
| zstd decompression | zstd-sys needs a C toolchain; host aarch64 Termux NDK clang unusable. Pure-Rust alternative or NDK cross-compile needed. |
| WebP decode | webp crate needs C compilation; same reason. |
| NEON SIMD mix kernel | gdx_audio mix loop is scalar; NEON path needs aarch64 target testing on device. |
| BVH rebalancing | gfx_bvh inserts/refits but never rotates; query cost degrades for highly dynamic scenes (TODO Phase 5). |
| Physics narrowphase/solver scope | gfx_pworld covers sphere-sphere and sphere-vs-static-plane only: no boxes, rotation, joints, sleeping, or islands (TODO Phase 5). |
| Avoidance obstacles | gfx_nav_avoid handles agent-agent only; static line-segment obstacles and ORCA-style LP are TODO Phase 5. |
| Scene hot paths scope | gfx_scene2d covers transform propagation only; effective-visibility caching, group queries and 3D transforms are TODO Phase 5. |
