# Android notes

## Toolchain (verify against the 4.1.4 docs before changing)
- Godot 4.1 Android builds expect the NDK version pinned in `platform/android/java/build.gradle`. Check the file and use that NDK for the C++ side.
- Rust: `rustup target add aarch64-linux-android x86_64-linux-android`.
- JDK 17, Android SDK (`ANDROID_HOME`), `ANDROID_NDK_ROOT`, SCons 4.x, Python 3.
- The Rust staticlib `rust/target/<abi>/release/libgdx_ffi.a` is linked into
  `libgodot_android.so` by `godot/drivers/wgpu_rd/SCsub`. Confirm the linker
  line includes `-landroid -llog` (from detect.py) and that the archive exists
  before scons runs.

## Build
1. `cd rust && cargo build --release --target aarch64-linux-android -p gdx_ffi`
2. `scons platform=android arch=arm64 target=template_release vulkan=no wgpu=yes opengl3=no` (in `godot/`) —
   `vulkan=no` keeps the stock Vulkan driver out; `wgpu=yes` compiles
   `drivers/wgpu_rd` and defines `WGPU_ENABLED`; `opengl3=no` drops GLES3.
   `scripts/build-templates.sh` and CI pass these automatically.
3. `cd godot/platform/android/java && ./gradlew generateGodotTemplates`
4. Templates land in `godot/bin/`. Use them as custom export templates in stock Godot 4.1.4.

## Runtime
- Driver selection: projects requesting `vulkan` (the Forward+/Mobile default)
  are served by the wgpu backend (`DisplayServerAndroid` aliases
  "vulkan" → "wgpu"). `rendering/rendering_device/driver.android = "wgpu"`
  selects it explicitly.
- Surface: `ANativeWindow*` is passed to `gdx_rd_init` (platform 1 =
  Android). Resize goes through `notify_surface_changed` →
  `RenderingDeviceWgpu::set_main_screen_size` → `gdx_rd_resize_screen`
  (surface reconfigure). Surface recreation after `surfaceDestroyed` requires
  a new `gdx_rd_init` — verify this path on device.
- Backends: wgpu Vulkan on device; GL fallbacks are not reliable for this
  feature set — log the adapter name and require Vulkan-class support.
- Texture formats: ETC2/ASTC natively supported by mobile GPUs; BC formats
  depend on the adapter (wgpu rejects them per-adapter at texture creation).
- 16 KB page size: check linker flags and NDK support before shipping.

## Test devices (fill in)
| Device | SoC / GPU | Android | Notes |
|---|---|---|---|
| | | | |
