use naga::back::glsl;
use naga::proc::BoundsCheckPolicies;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{ResourceBinding, ShaderStage};
use std::path::Path;

const SHADER: &str = "../crates/wallpaper-engine/src/scene.wgsl";

fn main() {
    println!("cargo::rerun-if-changed={SHADER}");
    println!("cargo::rerun-if-changed=build.rs");
    let source = std::fs::read_to_string(SHADER).expect("the shader");
    let module = naga::front::wgsl::parse_str(&source).expect("a shader without mistakes");
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("a valid shader");
    let options = glsl::Options {
        version: glsl::Version::Embedded {
            version: 310,
            is_webgl: false,
        },
        writer_flags: glsl::WriterFlags::empty(),
        binding_map: (0..8)
            .map(|binding| (ResourceBinding { group: 0, binding }, binding as u8))
            .collect(),
        ..glsl::Options::default()
    };
    let folder = std::env::var_os("OUT_DIR").expect("a folder for the output");
    for (stage, entry) in [
        (ShaderStage::Vertex, "piece"),
        (ShaderStage::Fragment, "pixel"),
        (ShaderStage::Fragment, "haze"),
        (ShaderStage::Vertex, "flake"),
        (ShaderStage::Fragment, "speck"),
    ] {
        let mut text = String::new();
        let pipeline = glsl::PipelineOptions {
            shader_stage: stage,
            entry_point: entry.into(),
            multiview: None,
        };
        glsl::Writer::new(
            &mut text,
            &module,
            &info,
            &options,
            &pipeline,
            BoundsCheckPolicies::default(),
        )
        .and_then(|mut writer| writer.write())
        .expect("a shader for OpenGL");
        let file = Path::new(&folder).join(format!("{entry}.glsl"));
        std::fs::write(file, text).expect("the output");
    }
}
