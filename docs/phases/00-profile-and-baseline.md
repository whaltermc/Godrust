# Phase 0: Profile and baseline

- [ ] Run `./scripts/setup-engine.sh`; confirm the vendored `godot/` (4.1.4-stable base) and `godot/modules/gdx_rust` are present
- [ ] Build stock arm64 `template_release` and `template_debug`; export a test project with them
- [ ] Capture on a real device: cold start, scene load, 2D-heavy, 3D-heavy, physics-heavy, particle-heavy
- [ ] Use Perfetto/simpleperf (and Tracy markers where useful)
- [ ] Fill `tracking/PROFILE.md`: subsystem, % of time, thread, CPU- or memory-bound
- [ ] Save baseline screenshots and physics replay hashes to `tracking/PARITY.md`
- [ ] Rewrite order = descending cost. Skip anything under about 2%.
