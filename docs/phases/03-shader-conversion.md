# Phase 3: Shader conversion

- [ ] Read `servers/rendering/shader_language.*`, `servers/rendering/shader_compiler.*`, `scene/resources/visual_shader.*`
- [ ] Modify ShaderCompiler output to Vulkan-flavoured GLSL (or add a new emitter)
- [ ] `gdx_shader`: GLSL to naga IR (glsl-in) to WGSL; map built-ins, hint_* uniforms, varyings and render_mode flags to bindings
- [ ] VisualShader: generate code first, then the same pipeline
- [ ] Disk cache of WGSL keyed by source hash + engine version
- [ ] Async pipeline compilation and warm-up; no frame hitches
- [ ] Errors reported with original file and line
- [ ] Test corpus: canvas_item, spatial, particles, sky, fog (add real game shaders)
- [ ] Compute shaders mapped to WGSL compute where Godot uses them
