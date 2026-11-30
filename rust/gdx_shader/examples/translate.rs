use std::env;
use std::fs;

use gdx_shader::caps::ShaderCaps;
use gdx_shader::lang::emit::translate;
use gdx_shader::lang::parser::parse;

fn main() {
    let mut args = env::args().skip(1);
    let path = match args.next() {
        Some(p) => p,
        None => {
            eprintln!("usage: translate <shader.gdshader>");
            std::process::exit(2);
        }
    };
    let source = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("failed to read {path}: {e}");
            std::process::exit(1);
        }
    };
    let caps = ShaderCaps::default();
    let ast = match parse(&source) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("parse failed: {e}");
            std::process::exit(1);
        }
    };
    let t = match translate(&ast, &caps) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("translation failed: {e}");
            std::process::exit(1);
        }
    };
    println!("// mode: {}", t.mode.name());
    println!("// render flags: 0x{:x}", t.render_flags);
    println!("// uniform buffer size: {}", t.uniform_buffer_size);
    for u in &t.uniforms {
        println!(
            "// uniform {} {} offset {} size {}",
            u.ty.name(),
            u.name,
            u.offset,
            u.size
        );
    }
    for tex in &t.textures {
        println!(
            "// texture {} {} group {} binding {} sampler binding {}",
            tex.ty.name(),
            tex.name,
            tex.group,
            tex.binding,
            tex.sampler_binding
        );
    }
    println!("{}", t.wgsl);

    match naga::front::wgsl::parse_str(&t.wgsl) {
        Ok(module) => {
            let mut validator = naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                caps.naga_capabilities(),
            );
            match validator.validate(&module) {
                Ok(_) => println!("// validation: ok"),
                Err(e) => {
                    let inner = e.into_inner();
                    eprintln!("// validation failed: {inner:?}");
                    std::process::exit(1);
                }
            }
        }
        Err(e) => {
            eprintln!("// parse failed: {e:?}");
            std::process::exit(1);
        }
    }
}
