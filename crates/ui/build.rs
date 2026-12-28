use std::fmt::Write;
use std::path::Path;
use usvg::tiny_skia_path::PathSegment;

fn title(name: &str) -> String {
    name.split('-')
        .map(|word| {
            let mut letters = word.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + letters.as_str()
            })
        })
        .collect()
}

fn collect(group: &usvg::Group, shapes: &mut Vec<String>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => collect(group, shapes),
            usvg::Node::Path(path) => {
                for segment in path.data().segments() {
                    shapes.push(match segment {
                        PathSegment::MoveTo(to) => format!("Move({:?},{:?})", to.x, to.y),
                        PathSegment::LineTo(to) => format!("Line({:?},{:?})", to.x, to.y),
                        PathSegment::QuadTo(one, to) => {
                            format!("Quad({:?},{:?},{:?},{:?})", one.x, one.y, to.x, to.y)
                        }
                        PathSegment::CubicTo(one, two, to) => format!(
                            "Cubic({:?},{:?},{:?},{:?},{:?},{:?})",
                            one.x, one.y, two.x, two.y, to.x, to.y
                        ),
                        PathSegment::Close => "Close".to_owned(),
                    });
                }
            }
            _ => {}
        }
    }
}

fn main() {
    println!("cargo::rerun-if-changed=icons");
    println!("cargo::rerun-if-changed=build.rs");
    let mut files: Vec<_> = std::fs::read_dir("icons")
        .expect("the icons")
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "svg"))
        .collect();
    files.sort();
    let mut names = String::new();
    let mut texts = String::new();
    let mut outlines = String::new();
    for file in &files {
        let name = file.file_stem().expect("a name").to_string_lossy();
        let data = std::fs::read(file).expect("an icon");
        let tree = usvg::Tree::from_data(
            &data,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )
        .expect("a valid icon");
        let mut shapes = Vec::new();
        collect(tree.root(), &mut shapes);
        write!(names, "{},", title(&name)).expect("text");
        write!(texts, "{name:?},").expect("text");
        write!(outlines, "&[{}],", shapes.join(",")).expect("text");
    }
    let count = files.len();
    let all = names.replace(',', ",Icon::");
    let all = all.trim_end_matches("Icon::");
    let code = format!(
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\npub enum Icon {{{names}}}\n\
         const ALL: [Icon; {count}] = [Icon::{all}];\n\
         const NAMES: [&str; {count}] = [{texts}];\n\
         const OUTLINES: [&[Step]; {count}] = [{outlines}];\n"
    );
    let folder = std::env::var_os("OUT_DIR").expect("a folder for the output");
    std::fs::write(Path::new(&folder).join("icons.rs"), code).expect("the output");
}
