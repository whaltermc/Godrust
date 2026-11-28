# Profiling Results: Stock 4.1.4 vs Rust wgpu Fork

## Device: [Device Model], Android [Version], ARM64

## Microbenchmarks (ns/op)

| Operation | Stock | Rust | Speedup |
|-----------|-------|------|---------|
| PCK open/parse | - | - | - |
| PCK lookup | - | - | - |
| PNG decode (1024x1024) | - | - | - |
| JPEG decode (1920x1080) | - | - | - |
| Font load | - | - | - |
| Font rasterize (32px) | - | - | - |
| Navmesh pathfind (1000 polys) | - | - | - |
| BVH insert (10000 AABBs) | - | - | - |
| BVH query (10000 AABBs) | - | - | - |
| BVH raycast (1000 rays) | - | - | - |
| Physics step (100 bodies) | - | - | - |
| Audio mix (32 ch, 48kHz) | - | - | - |
| Text shape (100 chars) | - | - | - |
| Glyph rasterize | - | - | - |
| Glyph atlas pack | - | - | - |
| Scene2D propagate (1000 nodes) | - | - | - |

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