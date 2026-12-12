# Profiling Results: Stock Godot 4.1.4 (Vulkan) vs Godrust (wgpu RD)

> STATUS: no device runs recorded yet. All rows are placeholders. Per AGENTS.md,
> every rewrite needs a before/after benchmark on a real device — run
> `scripts/build-templates.sh`, deploy to a device, and fill these in.
> Physics, audio and text use the stock servers unmodified, so there is nothing
> to benchmark against stock for those.

## Device: [Device Model], Android [Version], ARM64

## Frame benchmarks (ms/frame, same scene)

| Scene | Stock Vulkan | Godrust wgpu | Δ% |
|-------|--------------|--------------|----|
| 2d/sprite_1000 | - | - | - |
| 3d/pbr_spheres | - | - | - |
| 3d/shadows_cascaded | - | - | - |

## Microbenchmarks (ns/op)

| Operation | Stock | Godrust | Speedup |
|-----------|-------|---------|---------|
| texture upload 1024x1024 RGBA8 | - | - | - |
| buffer update 64 KiB | - | - | - |
| shader SPIR-V ingestion (first compile) | - | - | - |
| shader SPIR-V ingestion (cached pipeline) | - | - | - |
| draw_list record (1000 draws) | - | - | - |
| draw_list execute (1000 draws) | - | - | - |

## Notes

- Compare against stock Godot 4.1.4 built for Android with the Vulkan driver
  (`scons platform=android ...`), same scenes, same devices, locked clocks.
- wgpu-side per-pass overhead (encoder per list, no render-pass reuse) shows up
  in the 2D tilemap row first — many small passes.
