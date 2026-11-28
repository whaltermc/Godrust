# Phase 6: Cleanup and parity

- [ ] Delete `servers/rendering/renderer_rd/`, `drivers/gles3`, `drivers/vulkan`, `drivers/d3d12`, `drivers/metal` (after confirming no dependants)
- [ ] Remove unused SCons options and platform dirs (windows, linuxbsd, macos, ios, web) once Android builds without them
- [ ] Keep only `platform/android`; keep the editor sources but never build them
- [ ] Add the cargo-ndk step to the SCons build for all enabled Android ABIs
- [ ] Parity: screenshots, physics replay hashes, load times vs stock 4.1.4 on every test device
- [ ] Verify 16 KB page size compatibility, APK size, memory and thermal behaviour
- [ ] Export the final patch series to `patches/`

## Execution plan (drafted, nothing deleted yet)

Dependency scan done on the `rust-android` tree (4.1.4 has **no** `drivers/d3d12`
and **no** `drivers/metal`; those checklist lines are no-ops). Every milestone
gates on `ARCH=arm64 ./scripts/build-android.sh TARGET=template_debug` — run
one milestone per session, ccache on, to keep phone heat manageable.

### M1 — Decouple `DisplayServerAndroid` (prerequisite; do first)

`platform/android/display_server_android.cpp` is the only Android dependant of
the dead drivers. It includes `vulkan_context_android.h`,
`drivers/vulkan/rendering_device_vulkan.h` and `drivers/gles3/rasterizer_gles3.h`,
owns a `VulkanContextAndroid`/`RenderingDeviceVulkan` pair, and pushes
`"opengl3"`/`"vulkan"` into the driver list.

- [x] Strip the vulkan/GL context members and the driver-selection branches
      from `display_server_android.cpp` (includes, `window_get_native_handle`
      EGL cases, driver list → `wgpu`, ctor/dtor, vsync, `reset_window` →
      TODO stub); rendering goes through `RenderingServerWgpu`, which already
      creates its wgpu surface from the same `ANativeWindow*`
      (`gdx_gpu_create_surface(gpu, window_ptr)`).
- [x] `platform/android/SCsub`: drop `vulkan_context_android.cpp`.
- [x] `modules/openxr/config.py`: disable for now (its
      `extensions/openxr_vulkan_extension.cpp` needs `drivers/vulkan`; XR
      returns after a wgpu XR bridge exists). `modules/webxr` is web-only and
      disappears with the platform in M3.
- [x] Extra dependants found and fixed during the sweep:
      - `platform/android/os_android.{h,cpp}`: `native_window` was behind
        `#ifdef VULKAN_ENABLED` and `get_native_window()` returned `nullptr`
        without it — now unconditional (the wgpu renderer needs the window
        pointer). `gl_extensions` member dropped, `set_opengl_extensions` is
        a no-op (Java side still calls it).
      - `platform/android/detect.py`: `VULKAN_ENABLED`/`GLES3_ENABLED` are no
        longer defined on Android (link libs kept — driver sources still
        compile until M2; `-Wl,--gc-sections` strips them; volk semantics
        preserved). Termux box64 toolchain patch untouched.
      - `main/main.cpp`: wgpu fallbacks for `rendering/rendering_device/driver`
        hints, `renderer_hints` ("No renderers available" would otherwise
        fire), driver/renderer validation (accepts and forces `wgpu`).
- [ ] Gate (pending): arm64 build green, splash screen renders (boot image path).

### M2 — Delete renderers and drivers

Dependants confirmed by grep: `renderer_rd` ← `servers/rendering/SCsub`,
`display_server_android.cpp` (gone in M1), `modules/openxr` (off in M1),
`platform/{ios,linuxbsd,windows}` (gone in M3), and
**`servers/xr/xr_interface_extension.cpp:32` includes
`renderer_rd/storage_rd/texture_storage.h`** — strip that include (the RD
texture-share path becomes a stub returning `RID()` until a wgpu XR bridge
exists).

- [x] Delete `godot/servers/rendering/renderer_rd/` (git rm: 222 files,
      116,630 lines incl. shaders + generated `.gen.h` leftovers purged).
- [x] Strip the `renderer_rd/storage_rd/texture_storage.h` include from
      `servers/xr/xr_interface_extension.cpp` (stub the texture-share path →
      `RID()`).
- [x] Delete `godot/drivers/vulkan/`, `godot/drivers/gles3/` and
      `godot/drivers/gl_context/` (kept `drivers/png/`).
- [x] `servers/rendering/SCsub`: remove `SConscript("renderer_rd/SCsub")`.
- [x] Delete `rendering_server_default.cpp/h` (dead since `main.cpp` only
      news `RenderingServerWgpu`). Kept the shared cull/viewport/method layer
      (`renderer_canvas_cull`, `renderer_scene_cull`, `renderer_viewport`,
      `rendering_device*`, `shader_*`, `storage/`, `dummy/`, `environment/`) —
      it compiles standalone and `RenderingServer`'s base API +
      `register_server_types` (RDShaderFile) + lightmapper_rd/glslang modules
      need it. Fixed the two files that included the deleted
      `rendering_server_default.h`: `renderer_canvas_cull.cpp` and
      `renderer_scene_cull.cpp` (`RenderingServerDefault::redraw_request()`
      → no-op comment; change tracking is gone with the wgpu server).
      **`godot/tests/test_main.cpp`** switched to `RenderingServerWgpu`.
- [x] `drivers/SCsub`: drop gles3/vulkan/gl_context entries.
- [x] Extra dependants found and fixed during the sweep:
      - `platform/android/detect.py`: dropped `-lvulkan`/`-lGLESv3`/`-lEGL`
        (no symbols reference them any more).
      - `scu_builders.py`: removed the four renderer_rd SCU folders.
      - Purged artifacts: `platform/android/vulkan_context_android.os`,
        `godot-module/gdx_rust/register_types.android.template_release.arm64.o`.
      - Editor sources keep their renderer_rd references by design (plan:
        "keep the editor sources but never build them" — `tools=yes` builds
        are not supported in this fork).
- [ ] Gate (pending): arm64 build green; run a PCK-only smoke test.

### M3 — Platform and OS-driver deletion

- [ ] Delete `platform/{windows,linuxbsd,macos,ios,uwp,web}/` (uwp exists in
      4.1.4). Update `platform/SCsub`, `SConstruct` platform list, and
      regenerate `register_platform_apis.gen.cpp`.
- [ ] Delete OS-only audio/midi drivers: `drivers/{alsa,alsamidi,coreaudio,
      coremidi,pulseaudio,wasapi,windows,winmidi,xaudio2}/` (Android audio is
      `platform/android/audio_driver_opensl.cpp`, OpenSL ES — self-contained).
      **Keep `drivers/unix/`** — `platform/android/os_android.h` includes
      `drivers/unix/os_unix.h` and `os_android.cpp` includes
      `drivers/unix/file_access_unix.h` (POSIX file/net/thread layer).
- [ ] Sweep `main/main.cpp` GLOBAL_DEF blocks for per-platform driver hints
      (strings only; safe to leave, cleaner to prune).
- [ ] Keep editor sources unbuilt (`tools` target never built on Android).
- [ ] Gate: `scons platform=android` is the only build; Android template + a
      real game PCK boots.

### M4 — Rust staticlib in the SCons build

- [ ] `platform/android/SCsub` (or `scripts/build-android.sh`): add a cargo
      step producing `libgdx_ffi.a` per enabled ABI into
      `bin/libs/<abi>/`, before the ndk-build/gradle step. Support plain
      `cargo build --target aarch64-linux-android --features ...` with a
      `.cargo/config.toml` linker (host has no cargo-ndk), flag-guarded
      (`RUST_BUILD=auto|skip`), pinned to the workspace profile
      (`panic=abort`, `lto=fat`).
- [ ] Link the staticlib into `libgodot_android.so`; assert ABI version via
      `gdx_abi_version()` at startup (already done in `RenderingServerWgpu::init`).
- [ ] Gate: incremental Android build picks up Rust changes.

### M5 — Parity and device verification

- [ ] `tracking/PARITY.md` schema: per scene — screenshot hash (wgpu vs stock
      4.1.4 on the same device), physics replay hash (`gfx_pworld` fixed-step
      sequences), PCK load time.
- [ ] `tracking/PROFILE.md`: before/after rows for PCK decode, PNG decode,
      nav path, audio mix (micro benches runnable on-device via a tiny
      `#[no_mangle] pub extern "C" fn gdx_bench_*` harness).
- [ ] 16 KB page size: add `-Wl,-z,max-page-size=16384` to Android link flags
      (Android 15 requirement) in `platform/android/SCsub`.
- [ ] APK size, cold-start, memory and thermal log per milestone build.

### M6 — Patch export

- [ ] `git -C godot diff <BASE_COMMIT>` → `patches/0001-...series` (BASE_COMMIT
      from `build/GODOT_BASE_COMMIT`); document the regen command in
      `scripts/export-patches.sh`.
- [ ] Purge stray build artifacts before export: `godot-module/gdx_rust/
      register_types.android.template_release.arm64.o` and
      `platform/android/*.os` objects must not land in patches.
- [ ] Final gate: fresh clone + `./scripts/bootstrap.sh` + patches apply +
      arm64 build.
