# Profiling Results: Stock 4.1.4 vs Rust wgpu Fork

> STATUS: no device runs recorded yet. All rows are placeholders. Per AGENTS.md,
> every rewrite needs a before/after benchmark on a real device — run
> `scripts/build-android.sh`, deploy to a device, and fill these in. Rows for
> subsystems removed from the Rust workspace (navmesh/BVH/physics/audio/text)
> are n/a: those use the stock servers unmodified, so there is nothing to
> benchmark against stock.

## Device: [Device Model], Android [Version], ARM64

## Microbenchmarks (ns/op)

| Operation | Stock | Rust | Speedup |
|-----------|-------|------|---------|
| PCK open/parse | - | - | - |
| PCK lookup | - | - | - |
| PCK encrypted entry read+decrypt | - | - | - |
| PNG decode (1024x1024) | - | - | - |
| JPEG decode (1920x1080) | - | - | - |
| WAV decode | - | - | - |
| BC1/BC3 decode (1024x1024) | - | - | - |
| GLSL->WGSL shader convert (cached) | - | - | - |
| GLSL->WGSL shader convert (cold) | - | - | - |
| Scene2D propagate (1000 nodes) | - | - | - |
| Navmesh pathfind (1000 polys) | n/a | n/a | stock server used |
| BVH insert/query/raycast | n/a | n/a | stock physics used |
| Physics step (100 bodies) | n/a | n/a | stock physics used |
| Audio mix (32 ch, 48kHz) | n/a | n/a | stock audio used |
| Text shape / glyph rasterize | n/a | n/a | stock text server used |

## Frame Time (ms/frame)

| Scene | Stock Avg | Stock P99 | Rust Avg | Rust P99 | Δ% |
|-------|-----------|-----------|----------|----------|-----|
| 2d/sprite_1000 | - | - | - | - | - |
| 2d/ui_heavy | - | - | - | - | - |
| 3d/pbr_spheres | - | - | - | - | - |
| 3d/shadows_cascaded | - | - | - | - | - |

## Memory (MB)

| Metric | Stock | Rust | Δ% |
|--------|-------|------|-----|
| App startup | - | - | - |
| 2d/sprite_1000 | - | - | - |
| 3d/pbr_spheres | - | - | - |
| Peak (5 min gameplay) | - | - | - |

## Thermal (30 min sustained)

| Metric | Stock | Rust |
|--------|-------|------|
| Avg temp (°C) | - | - |
| Throttling events | - | - |
| FPS drop after 10 min | - | - |

## APK Size

| Variant | Stock | Rust | Δ% |
|---------|-------|------|-----|
| template_debug (arm64) | - | - | - |
| template_release (arm64) | - | - | - |

## 16KB Page Size

| Check | Status |
|-------|--------|
| ELF alignment | [ ] |
| Shared lib loading | [ ] |
| malloc alignment | [ ] |