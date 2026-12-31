use crate::config::{self, Config};
use crate::papers::{self, Paper, THUMB};
use crate::remote;
use crate::walls::{self, Walls};
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use zestshell_common::zestwm::{self, Colours, Theme};
use zestshell_common::{files, process};
use zestshell_hue::fonts::{self, Face};
use zestshell_hue::{
    List, Mode, Palette, Rgb, THEME, appearance, average, hex, icons, palette_of, read_hex, render,
    source, theme_file,
};
use zestwall_engine::picture::{self, Background};
use zestwall_engine::{Area, Size};

const LONGEST_COMMAND: Duration = Duration::from_secs(20);
const SAMPLE: f32 = 512.0;
const QUALITY: u8 = 86;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    mode: Option<String>,
    made: Option<Made>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Made {
    source: String,
    scheme: String,
    mode: String,
    image: PathBuf,
    icons: bool,
    templates: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<Colours>,
}

fn kept_file() -> PathBuf {
    files::state().join("colours.json")
}

fn kept() -> Kept {
    std::fs::read(kept_file())
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

fn keep(kept: &Kept) -> Result<(), String> {
    let text = serde_json::to_string(kept).map_err(|error| error.to_string())?;
    files::replace(&kept_file(), &text).map_err(|error| error.to_string())
}

fn quoted(words: &[&str]) -> Option<Vec<String>> {
    let program = process::own_program().ok()?;
    let words = std::iter::once(program.to_string_lossy().as_ref())
        .chain(words.iter().copied())
        .map(process::quote)
        .collect();
    Some(words)
}

pub fn command(words: &[&str]) -> Option<String> {
    quoted(words).map(|words| words.join(" "))
}

pub fn start(words: &[&str]) {
    let Some(words) = quoted(words) else {
        return;
    };
    let command = format!(
        "problem=$({0} 2>&1 >/dev/null) || {1} problem \"$problem\"",
        words.join(" "),
        words[0]
    );
    if let Err(error) = process::start(&command) {
        eprintln!("zestshell: {error}");
    }
}

pub fn mode() -> Mode {
    appearance::mode().unwrap_or_else(|| match kept().mode.as_deref() {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    })
}

fn first_picture(path: &Path, side: f32) -> Result<image::DynamicImage, String> {
    match picture::open(path, Size::new(side, side))? {
        Background::Still(picture) | Background::Moving(_, picture) => Ok(picture),
    }
}

fn hue(main: &Path, files: &[PathBuf]) -> Result<Rgb, String> {
    let shares = walls::shares(files);
    let found: Vec<(usize, Result<Rgb, String>)> = std::thread::scope(|scope| {
        let threads: Vec<_> = shares
            .into_iter()
            .map(|(file, share)| {
                let read = move || Ok(source(&first_picture(file, SAMPLE)?.into_rgb8()));
                (share, scope.spawn(read))
            })
            .collect();
        threads
            .into_iter()
            .map(|(share, thread)| {
                let found = thread.join();
                (
                    share,
                    found.unwrap_or_else(|_| Err("it cannot be read".into())),
                )
            })
            .collect()
    });
    let mut colours = Vec::new();
    let mut problem = format!("{}: it has no colours", main.display());
    for (share, found) in found {
        match found {
            Ok(colour) => colours.extend(std::iter::repeat_n(colour, share)),
            Err(error) => problem = error,
        }
    }
    average(&colours).ok_or(problem)
}

fn made(config: &Config, mode: Mode) -> Result<Option<Made>, String> {
    let Some((image, files)) = Walls::load().sources(config) else {
        return Ok(None);
    };
    Ok(Some(Made {
        source: hex(hue(&image, &files)?),
        scheme: config.colours.scheme.name().into(),
        mode: mode.name().into(),
        icons: config.colours.icons,
        templates: config.colours.templates.clone(),
        image,
        theme: None,
    }))
}

fn made_by(theme: &Theme, config: &Config, mode: Mode) -> Option<Made> {
    let colours = theme.colours_for(mode == Mode::Light)?;
    let image = Walls::load().background();
    Some(Made {
        source: colours.get("accent")?.clone(),
        scheme: String::new(),
        mode: mode.name().into(),
        icons: config.colours.icons,
        templates: config.colours.templates.clone(),
        image: image.unwrap_or_default(),
        theme: Some(colours.clone()),
    })
}

fn wanted(config: &Config, mode: Mode) -> Result<Option<Made>, String> {
    match zestwm::theme() {
        Some(theme) if !theme.dynamic => Ok(made_by(&theme, config, mode)),
        None if !config.colours.from_wallpaper => Ok(None),
        _ => made(config, mode),
    }
}

fn colour(config: &Config, made: &Made, mode: Mode) -> Result<Vec<String>, String> {
    let file = made.image.as_path();
    let wrong = "the colour is not valid";
    let palette = match &made.theme {
        Some(colours) => palette_of(colours).ok_or(wrong)?,
        None => {
            let source = read_hex(&made.source).ok_or(wrong)?;
            Palette::new(source, config.colours.scheme).with_standard_colours()
        }
    };
    let theme = render(THEME, &palette, mode, file)?;
    files::replace(&theme_file(), &theme).map_err(|error| error.to_string())?;
    let mut problems = Vec::new();
    for list in &config.colours.templates {
        match List::load(&files::expand(list)) {
            Ok(list) => problems.extend(list.write(&palette, mode, file)),
            Err(error) => problems.push(error),
        }
    }
    let mut icon_theme = None;
    if config.colours.icons {
        let accent = palette
            .shade("primary")
            .map_or(palette.source(), |shade| shade.of(Mode::Dark));
        let folder = files::home().join(".local/share/icons");
        match icons::build(Path::new(icons::PAPIRUS), &folder, accent) {
            Ok(true) => icon_theme = appearance::icons_for(mode),
            Ok(false) => {}
            Err(error) => problems.push(format!("the icon theme: {error}")),
        }
    }
    problems.extend(appearance::apply(&appearance::Look {
        mode,
        icons: icon_theme,
        gtk: appearance::gtk_for(mode),
    }));
    Ok(problems)
}

fn after(config: &Config) -> Vec<String> {
    let mut problems = Vec::new();
    for command in &config.colours.after {
        let child = Command::new("sh")
            .args(["-c", command])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else {
            problems.push(format!("{command} does not start"));
            continue;
        };
        let until = Instant::now() + LONGEST_COMMAND;
        loop {
            match child.try_wait() {
                Ok(None) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    problems.push(format!("{command} takes too long"));
                    break;
                }
                _ => break,
            }
        }
    }
    problems
}

fn finish(problems: Vec<String>) -> Result<(), String> {
    let _ = remote::tell(&["refresh"]);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

fn lock() -> Result<File, String> {
    let path = files::state().join("colours.lock");
    let text = |error: std::io::Error| format!("{}: {error}", path.display());
    std::fs::create_dir_all(files::state()).map_err(text)?;
    let file = File::create(&path).map_err(text)?;
    file.lock().map_err(text)?;
    Ok(file)
}

fn renew(config: &Config, mode: Mode, always: bool) -> Result<(), String> {
    let mut kept = kept();
    let made = wanted(config, mode)?;
    let mut problems = match &made {
        Some(made) if !always && kept.made.as_ref() == Some(made) => return Ok(()),
        Some(made) => colour(config, made, mode)?,
        None if !always => return Ok(()),
        None => appearance::apply(&appearance::Look {
            mode,
            icons: appearance::icons_for(mode),
            gtk: appearance::gtk_for(mode),
        }),
    };
    kept.mode = Some(mode.name().to_owned());
    kept.made = made;
    keep(&kept)?;
    problems.extend(after(config));
    finish(problems)
}

pub fn follow() -> Result<(), String> {
    let _lock = lock()?;
    renew(&Config::load(&config::file())?, mode(), false)
}

pub fn changed_fonts(old: &Config, new: &Config) -> Vec<Face> {
    if !new.fonts_everywhere {
        return Vec::new();
    }
    let is_new = !old.fonts_everywhere;
    let mut faces = Vec::new();
    if is_new || old.font != new.font {
        faces.push(Face::Text);
    }
    if new.fixed_font.is_some() && (is_new || old.fixed_font != new.fixed_font) {
        faces.push(Face::Fixed);
    }
    faces
}

pub fn spread_fonts(names: &[&str]) -> Result<(), String> {
    let config = Config::load(&config::file())?;
    let _lock = lock()?;
    let mut problems = Vec::new();
    for name in names {
        let (face, font) = match *name {
            "text" => (Face::Text, Some(&config.font)),
            "fixed" => (Face::Fixed, config.fixed_font.as_ref()),
            _ => return Err(format!("{name} is not text or fixed")),
        };
        if let Some(font) = font {
            problems.extend(fonts::apply(face, font));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

pub fn set_wallpaper(file: &Path, monitor: Option<&str>) -> Result<(), String> {
    let config = Config::load(&config::file())?;
    let file = std::path::absolute(file).map_err(|error| error.to_string())?;
    let name = file.to_str().ok_or("the path is not UTF-8")?;
    first_picture(&file, 64.0)?;
    let mut words = vec!["set", name];
    if let Some(monitor) = monitor {
        words.extend(["--monitor", monitor]);
    }
    let _lock = lock()?;
    process::output("zestwall", &words)?;
    let _ = remote::tell(&["refresh"]);
    renew(&config, mode(), false)
}

pub fn chance() -> usize {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            since.subsec_nanos() as usize ^ since.as_secs() as usize
        })
}

pub fn random_wallpaper() -> Result<(), String> {
    let config = Config::load(&config::file())?;
    let current = Walls::load().background();
    let mut list = papers::list(&config.wallpapers.places());
    list.retain(|paper| Some(&paper.path) != current.as_ref());
    if list.is_empty() {
        return Err("there is no other wallpaper in the folders".into());
    }
    let paper: &Paper = &list[chance() % list.len()];
    set_wallpaper(&paper.path, None)?;
    println!("{}", paper.path.display());
    Ok(())
}

pub fn set_mode(name: &str) -> Result<(), String> {
    let config = Config::load(&config::file())?;
    let mode = match name {
        "dark" => Mode::Dark,
        "light" => Mode::Light,
        "toggle" => mode().other(),
        "refresh" => mode(),
        _ => return Err(format!("{name} is not dark, light, toggle or refresh")),
    };
    let _lock = lock()?;
    renew(&config, mode, true)
}

fn make_thumb(paper: &Paper, to: &Path) -> Result<(), String> {
    let (width, height) = THUMB;
    let picture = first_picture(&paper.path, width as f32 * 2.0)?;
    let size = picture::size(&picture);
    let whole = zestwall_engine::covered(
        Area::new(0.0, 0.0, width as f32, height as f32),
        Size::new(width as f32, height as f32),
        size,
    );
    let small = picture::cut(&picture, whole, width, height);
    let part = to.with_extension("part");
    let file = std::fs::File::create(&part).map_err(|error| error.to_string())?;
    JpegEncoder::new_with_quality(std::io::BufWriter::new(file), QUALITY)
        .encode_image(&small)
        .map_err(|error| error.to_string())?;
    std::fs::rename(&part, to).map_err(|error| error.to_string())
}

pub fn make_thumbs() -> Result<(), String> {
    let config = Config::load(&config::file())?;
    let folder = papers::thumbs();
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let list = papers::list(&config.wallpapers.places());
    let mut wanted = BTreeSet::new();
    let mut output = std::io::stdout();
    for paper in &list {
        let thumb = paper.thumb();
        if !thumb.exists() {
            match make_thumb(paper, &thumb) {
                Ok(()) => {
                    let line = format!("{}\n", paper.path.display());
                    if output.write_all(line.as_bytes()).is_err() {
                        return Ok(());
                    }
                }
                Err(error) => eprintln!("zestshell: {}: {error}", paper.path.display()),
            }
        }
        wanted.insert(thumb);
    }
    if list.is_empty() {
        return Ok(());
    }
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if !wanted.contains(&path) {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_font_that_changed_is_given_to_other_programs() {
        let config = |font: &str, fixed: Option<&str>, everywhere: bool| Config {
            font: font.into(),
            fixed_font: fixed.map(Into::into),
            fonts_everywhere: everywhere,
            ..Config::default()
        };
        let old = config("A", Some("M"), true);
        for (new, faces) in [
            (config("A", Some("M"), true), vec![]),
            (config("B", Some("M"), true), vec![Face::Text]),
            (config("A", Some("N"), true), vec![Face::Fixed]),
            (config("A", None, true), vec![]),
            (config("B", Some("N"), false), vec![]),
        ] {
            assert_eq!(changed_fonts(&old, &new), faces);
        }
        let off = config("A", Some("M"), false);
        assert_eq!(changed_fonts(&off, &old), [Face::Text, Face::Fixed]);
        let on = config("A", None, true);
        assert_eq!(changed_fonts(&off, &on), [Face::Text]);
    }
}
