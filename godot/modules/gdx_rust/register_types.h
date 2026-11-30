#ifndef GDX_RUST_REGISTER_TYPES_H
#define GDX_RUST_REGISTER_TYPES_H

#include "modules/register_module_types.h"

void initialize_gdx_rust_module(ModuleInitializationLevel p_level);
void uninitialize_gdx_rust_module(ModuleInitializationLevel p_level);

/// Early module bootstrap: initialises the Rust core and registers
/// PackSourceRust so it is in place BEFORE ProjectSettings::setup parses the
/// main pack. Called from main.cpp; idempotent, safe to call multiple times
/// (the normal MODULE_INITIALIZATION_LEVEL_CORE pass becomes a no-op).
void gdx_rust_early_init();

#endif // GDX_RUST_REGISTER_TYPES_H
