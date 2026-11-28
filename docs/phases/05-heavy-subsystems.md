# Phase 5: Other heavy subsystems (profile order)

- [ ] Physics: broadphase (BVH), narrowphase, solver, raycasts (optionally rapier2d/rapier3d behind the PhysicsServer API)
  - [x] BVH broadphase (insert/remove/AABB query/ray cast) in `gdx_physics` (3 tests pass; rebalancing not started)
  - [x] Narrowphase + sequential-impulse solver for sphere-sphere and sphere-vs-static-plane in `gdx_physics` `gfx_pworld_*` (5 tests pass: gravity, elastic swap, resting contact, bounce, invalid input; boxes/rotation/joints not started)
- [ ] Navigation: mesh baking, pathfinding, avoidance
  - [x] Navmesh + A* pathfinding in `gdx_physics` (8 tests pass)
  - [x] Crowd avoidance (velocity-space sampling over preferred velocities, synchronous update) in `gdx_physics` `gfx_nav_avoid_*` (5 tests pass incl. 240-step head-on no-overlap sim; line obstacles + ORCA LP not started)
- [ ] Audio: mixer, resampling, effects (NEON)
  - [x] Mixer core in `gdx_audio` (buffers/channels/pan/pitch/loop, 6 tests pass; NEON + effects not started)
- [ ] Text: shaping and glyph cache (rustybuzz + swash or fontdue)
  - [x] Shaping (rustybuzz 0.20.1) + rasterize (swash 0.2.10) + glyph atlas w/ shelf packing in `gdx_text` (5 tests pass)
- [ ] Scene hot paths: transform propagation, visibility, group queries (benchmark the Variant boundary first)
  - [x] Scene2D batch transform propagation in `gdx_core` `gfx_scene2d_*` (6 crate tests pass; Godot-parity `Transform2D::operator*`, dirty-subtree walks, slot reuse; visibility/group queries + 3D not started)
- [ ] Core containers (HashMap, StringName, String/UTF-8, RID owner) only if measured
- [ ] GDScript VM only if the profile shows it dominates
- [ ] Each item: benchmark before/after on device, parity test, a `RUST_<NAME>` SCons flag until proven
  - [ ] Device benchmarks blocked: full engine builds overheat the phone (see tracking/PROFILE.md)
