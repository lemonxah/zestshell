use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{ShaderStage, proc::BoundsCheckPolicies};

#[test]
fn the_shader_is_valid_and_can_be_translated() {
    let module = naga::front::wgsl::parse_str(zestwall_engine::SHADER)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(zestwall_engine::SHADER)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap();
    for (stage, entry) in [
        (ShaderStage::Vertex, "corner"),
        (ShaderStage::Fragment, "pixel"),
        (ShaderStage::Fragment, "haze"),
        (ShaderStage::Vertex, "flake"),
        (ShaderStage::Fragment, "speck"),
    ] {
        let mut text = String::new();
        let options = glsl::Options {
            version: glsl::Version::Embedded {
                version: 310,
                is_webgl: false,
            },
            ..glsl::Options::default()
        };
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
        .unwrap()
        .write()
        .unwrap();
        assert!(text.contains("void main"), "{entry}");
    }
}
