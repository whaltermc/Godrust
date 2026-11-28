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

| Feature | Stock | Rust | Notes |
|---------|-------|------|-------|
| 2D Sprites | ✅ | ✅ | |
| 2D Text/Fonts | ✅ | ✅ | rustybuzz + swash |
| 2D Particles | ✅ | [ ] | |
| 2D Tilemaps | ✅ | [ ] | |
| 3D Mesh Rendering | ✅ | ✅ | wgpu |
| 3D PBR Materials | ✅ | [ ] | |
| 3D Shadows | ✅ | [ ] | |
| 3D Skeletal Anim | ✅ | [ ] | |
| 3D Navigation | ✅ | ✅ | navmesh + avoidance |
| 2D Physics | ✅ | [ ] | BVH + solver |
| 3D Physics | ✅ | [ ] | |
| Audio | ✅ | ✅ | Mixer + resampling |
| Video | ✅ | [ ] | |
| Input | ✅ | [ ] | |
| Networking | ✅ | [ ] | |
| XR | ✅ | [ ] | Disabled (embree off) |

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
| Shader compilation | [ ] |
| Export template | [ ] |