# Android notes

## Toolchain (verify against the 4.1.4 docs before changing)
- Godot 4.1 Android builds expect the NDK version pinned in `platform/android/java/build.gradle` (r23c at the 4.1 release). Check the file and use that NDK for the C++ side.
- Rust: `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`, plus `cargo install cargo-ndk cbindgen`.
- JDK 17, Android SDK (`ANDROID_HOME`), `ANDROID_NDK_ROOT`, SCons 4.x, Python 3.
- Link the Rust staticlib into `libgodrust_android.so`. Confirm the linker line includes `-lm -ldl -llog -landroid`.

## Build
1. `cargo ndk -t arm64-v8a build --release -p gdx_ffi`
2. `scons platform=android arch=arm64 target=template_release vulkan=no opengl3=no` (in `godot/`) — `vulkan=no opengl3=no` are required: the stock C++ renderers the Rust/wgpu renderer replaced (RenderingDevice + Forward+/Mobile, GLES3, and their thirdparty volk/VMA/glslang) must not be compiled into the template. `scripts/build-templates.sh` and CI already pass them.
3. `cd godot/platform/android/java && ./gradlew generateGodotTemplates`
4. Templates land in `godot/bin/`. Use them as custom export templates in stock Godot 4.1.4.

## Runtime
- Surface: ANativeWindow -> raw-window-handle -> wgpu surface. Destroy and recreate on `surfaceDestroyed/surfaceCreated`; rebuild swapchain on rotation and resize.
- Backends: Vulkan primary; GLES fallback inside wgpu. Log adapter name, driver and limits on startup.
- Textures: ETC2/ASTC native. BC formats need the CPU fallback in `gdx_io`.
- Memory: honour `onTrimMemory`; stream textures; mip budgets.
- Profiling: Perfetto + simpleperf on device; Tracy for Rust and C++ zones.
- 16 KB page size: check linker flags and NDK support before shipping.

## Test devices (fill in)
| Device | SoC / GPU | Android | Notes |
|---|---|---|---|
| | | | |
