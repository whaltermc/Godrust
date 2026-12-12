# Parity Test Matrix: Stock Godot 4.1.4 (Vulkan) vs Godrust (wgpu RD)

The wgpu backend implements `RenderingDevice`; the stock Forward+ and
Forward Mobile renderers run unchanged on top of it. Parity therefore means:
same stock renderer features, different `RenderingDevice` implementation.

## Test Scenes

| Scene | Description | Stock (Vulkan) FPS | Godrust (wgpu) FPS | Δ% | Pass |
|-------|-------------|--------------------|--------------------|----|------|
| 2d/sprite_1000 | 1000 sprites, no logic | - | - | - | [ ] |
| 2d/ui_heavy | Complex UI, 500 controls | - | - | - | [ ] |
| 2d/particles_5000 | 5000 particles, GPU | - | - | - | [ ] |
| 2d/tilemap_100x100 | Large tilemap | - | - | - | [ ] |
| 3d/pbr_spheres | 100 PBR spheres, IBL | - | - | - | [ ] |
| 3d/shadows_cascaded | 4 cascade shadows | - | - | - | [ ] |
| 3d/skinned_100 | 100 animated meshes | - | - | - | [ ] |
| 3d/navmesh_500_agents | 500 nav agents | - | - | - | [ ] |

## Functional Parity

| Feature | Stock | Godrust | Notes |
|---------|-------|---------|-------|
| Forward+ renderer | ✅ (Vulkan) | [ ] | same renderer code, wgpu RD underneath |
| Forward Mobile renderer | ✅ (Vulkan) | [ ] | same |
| 2D canvas / sprites | ✅ | [ ] | canvas batcher emits RD calls; unmodified |
| 2D Text/Fonts | ✅ | [ ] | TextServerAdvanced unmodified |
| 2D Particles | ✅ | [ ] | RD compute path |
| 3D Mesh Rendering | ✅ | [ ] | RD vertex/index buffers + pipelines |
| 3D PBR Materials | ✅ | [ ] | stock shaders, SPIR-V ingestion |
| 3D Shadows | ✅ | [ ] | depth bias supported via FfiRenderPipelineDesc |
| 3D Skeletal Anim | ✅ | [ ] | storage-buffer skinning |
| Physics/Audio/Text/Input/Network | ✅ | ✅ | stock servers, untouched |
| Video | ✅ | [ ] | depends on 2D path |
| XR | ✅ | ❌ | multiview unsupported (see STUBS.md) |

## SPIR-V / shader parity checks

| Check | Status |
|-------|--------|
| Combined sampler split (sampler2D → texture + sampler at +500) | [x] unit-tested in `rust/gdx_ffi/tests` |
| Vertex input mask from SPIR-V | [x] unit-tested |
| Workgroup size from SPIR-V | [x] unit-tested |
| Specialization constants | [x] unit-tested |
| Full scene shader compile on device | [ ] |
| Texel-buffer (samplerBuffer) effects | [ ] known lossy (STUBS.md) |

## Screenshot Comparison

| Scene | Stock Screenshot | Godrust Screenshot | Diff % |
|-------|------------------|--------------------|--------|
| 2d/ui_heavy | - | - | - |
| 3d/pbr_spheres | - | - | - |

## Regression Tests

| Test | Status |
|------|--------|
| Project load/save | [ ] |
| Scene instancing | [ ] |
| Resource import | [ ] |
| Rust unit tests (`cargo test -p gdx_ffi`) | [x] |
| Android template build (`scons platform=android ... wgpu=yes`) | [ ] |
| Export template run on device | [ ] |
