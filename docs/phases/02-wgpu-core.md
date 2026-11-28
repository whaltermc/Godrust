# Phase 2: wgpu core

- [ ] Pin wgpu and naga versions in `rust/Cargo.toml` (workspace dependencies)
- [ ] Surface from ANativeWindow; handle loss/recreate, rotation, resize, vsync modes
- [ ] Frame loop: clear + present, then a textured quad
- [ ] `RenderingServerWgpu` skeleton in the module; every method present, stubs listed in `tracking/STUBS.md`
- [ ] Vertical slice: 2D canvas (CanvasItem, sprites, tilemaps, 2D lights, batching)
- [ ] Then: textures, meshes/surfaces, materials/shaders, viewports/render targets, screen texture, MSAA (max 4x)
- [ ] Render graph with explicit load/store ops tuned for tile-based GPUs
- [ ] Remove Forward+/Mobile/GLES3/RenderingDevice code only after the slice runs on device
- [ ] Verify against stock screenshots; record numbers
