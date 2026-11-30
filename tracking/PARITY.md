# Parity Test Matrix: Godot 4.1.4 Stock vs Rust wgpu Fork

## Test Scenes

| Scene | Description | Stock FPS | Rust FPS | Δ% | Pass |
|-------|-------------|-----------|----------|-----|------|
| 2d/sprite_1000 | 1000 sprites, no logic | - | - | - | [ ] |
| 2d/ui_heavy | Complex UI, 500 controls | - | - | - | [ ] |
| 2d/particles_5000 | 5000 particles, GPU | - | - | - | [ ] |
| 2d/tilemap_100x100 | Large tilemap | - | - | - | [ ] |
| 3d/pbr_spheres | 100 PBR spheres, IBL | - | - | - | [ ] |
| 3d/shadows_cascaded | 4 cascade shadows | - | - | - | [ ] |
| 3d/skinned_100 | 100 animated meshes | - | - | - | [ ] |
| 3d/navmesh_500_agents | 500 nav agents | - | - | - | [ ] |

## Functional Parity

| Feature | Stock | Rust fork | Notes |
|---------|-------|-----------|-------|
| 2D Sprites | ✅ | ✅ | wgpu canvas path (cmd_type 0-5), device-verified pending |
| 2D Text/Fonts | ✅ | stock | gdx_text removed; stock TextServerAdvanced used |
| 2D Particles | ✅ | [ ] | stub |
| 2D Tilemaps | ✅ | [ ] | stub |
| 3D Mesh Rendering | ✅ | implemented | cmd_type 100 + aux stride/u32-index contract, depth-tested pipeline, instance mat4 buffer; device-verified pending |
| 3D PBR Materials | ✅ | [ ] | material params stored; no PBR shading yet |
| 3D Shadows | ✅ | [ ] | stub |
| 3D Skeletal Anim | ✅ | [ ] | stub |
| 3D Navigation | ✅ | stock | gdx_physics removed; stock NavigationServer3D used |
| 2D Physics | ✅ | stock | stock GodotPhysics2D used |
| 3D Physics | ✅ | stock | stock GodotPhysics3D used |
| Audio | ✅ | stock | gdx_audio removed; stock AudioServer (OpenSL) used |
| Video | ✅ | [ ] | stub |
| Input | ✅ | stock | untouched |
| Networking | ✅ | stock | untouched |
| XR | ✅ | [ ] | disabled |

## Screenshot Comparison

| Scene | Stock Screenshot | Rust Screenshot | Diff % |
|-------|------------------|-----------------|--------|
| 2d/ui_heavy | - | - | - |
| 3d/pbr_spheres | - | - | - |

## Regression Tests

| Test | Status |
|------|--------|
| Project load/save | [ ] |
| Scene instancing | [ ] |
| Resource import | [ ] |
| PCK zero-copy mmap I/O | [x] (gdx_pck_open_path, gdx_pck_entry_view_at_offset, FileAccessPackRust) |
| Shader compilation | [x] (Godot Shader Language translated directly to WGSL, validated with naga) |
| Export template | [ ] |