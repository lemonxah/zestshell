use crate::canvas::Canvas;
use crate::colour::Colour;
use crate::emoji;
use crate::node::{Align, Rect, Size};
use cosmic_text::fontdb::{Database, Source};
use cosmic_text::{
    Attrs, Buffer, Ellipsize, EllipsizeHeightLimit, Family, FeatureTag, FontFeatures, FontSystem,
    Metrics, Shaping, SwashCache, Weight, Wrap,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const LINE: f32 = 1.3;
const NARROW: f32 = 1.5;
const LETTER: f32 = 100.0;
const USUAL_CAPITAL: f32 = 0.7;
const ENDLESS: f32 = 1e6;
const MOST_IMAGES: usize = 1200;
const CUTS: usize = 6;
const WEIGHTS: [u16; 3] = [400, 600, 700];
const EVEN_DIGITS: FeatureTag = FeatureTag::new(b"tnum");

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    pub size: f32,
    pub weight: u16,
    pub colour: Colour,
    pub lines: u16,
    pub align: Align,
    pub room: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    text: String,
    size: u32,
    weight: u16,
    width: Option<u32>,
    lines: u16,
    align: Align,
}

struct Shaped {
    buffer: Buffer,
    size: Size,
    is_placed: bool,
    used: bool,
}

pub struct Fonts {
    system: FontSystem,
    images: SwashCache,
    family: String,
    emoji: Option<String>,
    shaped: HashMap<Key, Shaped>,
    capitals: HashMap<u16, f32>,
    tried: HashSet<char>,
    files: HashSet<PathBuf>,
}

fn matching(pattern: &str) -> Option<(PathBuf, String)> {
    let output = Command::new("fc-match")
        .args(["-f", "%{file}\n%{family[0]}", pattern])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let (file, family) = text.split_once('\n')?;
    Some((file.into(), family.to_owned()))
}

fn cut_after(buffer: &Buffer, lines: usize, cut: usize) -> Option<String> {
    let mut runs = buffer.layout_runs();
    let last = runs.nth(lines - 1)?;
    runs.next()?;
    let mut text = String::new();
    for line in &buffer.lines[..last.line_i] {
        text.push_str(line.text());
        text.push('\n');
    }
    let end = last.glyphs.iter().map(|glyph| glyph.end).max().unwrap_or(0);
    let whole = last.text.get(..end)?.trim_end_matches(['…', ' ']);
    let kept = whole.chars().count().saturating_sub(cut);
    text.extend(whole.chars().take(kept));
    text.truncate(text.trim_end().len());
    text.push('…');
    Some(text)
}

fn is_blank(letter: char) -> bool {
    letter.is_whitespace()
        || letter.is_control()
        || matches!(
            letter,
            '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' | '\u{2060}'..='\u{206f}'
        )
}

impl Fonts {
    pub fn new(family: &str) -> Self {
        let mut database = Database::new();
        let mut files = HashSet::new();
        let mut name = family.to_owned();
        for weight in WEIGHTS {
            let pattern = format!("{family}:weight={}", weight_of(weight));
            if let Some((file, found)) = matching(&pattern)
                && files.insert(file.clone())
            {
                name = found;
                database.load_font_source(Source::File(file));
            }
        }
        database.set_sans_serif_family(&name);
        let locale = std::env::var("LANG")
            .ok()
            .and_then(|lang| Some(lang.split('.').next()?.replace('_', "-")))
            .filter(|lang| lang.len() > 1)
            .unwrap_or_else(|| "en-US".into());
        Self {
            system: FontSystem::new_with_locale_and_db(locale, database),
            images: SwashCache::new(),
            family: name,
            emoji: None,
            shaped: HashMap::new(),
            capitals: HashMap::new(),
            tried: HashSet::new(),
            files,
        }
    }

    pub fn family(&self) -> &str {
        &self.family
    }

    fn shape(&mut self, key: &Key) -> Shaped {
        let mut buffer = self.shape_once(key);
        let missing: Vec<char> = buffer
            .layout_runs()
            .flat_map(|run| {
                run.glyphs
                    .iter()
                    .filter(|glyph| glyph.glyph_id == 0)
                    .filter_map(|glyph| run.text.get(glyph.start..)?.chars().next())
                    .collect::<Vec<_>>()
            })
            .filter(|letter| !is_blank(*letter))
            .collect();
        let mut has_more = false;
        for letter in missing {
            if self.tried.insert(letter) {
                let pattern = format!("{}:charset={:x}", self.family, u32::from(letter));
                if let Some((file, _)) = matching(&pattern)
                    && self.files.insert(file.clone())
                {
                    self.system.db_mut().load_font_source(Source::File(file));
                    has_more = true;
                }
            }
        }
        if has_more {
            buffer = self.shape_once(key);
        }
        if key.width.is_some() && key.lines > 1 {
            let mut shorter = key.clone();
            for cut in 1..=CUTS {
                let Some(text) = cut_after(&buffer, usize::from(key.lines), cut) else {
                    break;
                };
                shorter.text = text;
                buffer = self.shape_once(&shorter);
            }
        }
        let mut size = Size::default();
        for run in buffer.layout_runs() {
            size.width = size.width.max(run.line_w);
            size.height = size.height.max(run.line_top + run.line_height);
        }
        size.width = size.width.ceil();
        Shaped {
            buffer,
            size,
            is_placed: key.width.is_some(),
            used: true,
        }
    }

    fn load_emoji(&mut self) {
        if self.emoji.is_some() {
            return;
        }
        let (file, family) = matching("emoji").unwrap_or_default();
        if !family.is_empty() && self.files.insert(file.clone()) {
            self.system.db_mut().load_font_source(Source::File(file));
        }
        self.emoji = Some(family);
    }

    fn shape_once(&mut self, key: &Key) -> Buffer {
        let parts = emoji::parts(&key.text);
        if parts.iter().any(|(_, is_emoji)| *is_emoji) {
            self.load_emoji();
        }
        let size = f32::from_bits(key.size);
        let mut buffer = Buffer::new(
            &mut self.system,
            Metrics::new(size, (size * LINE).round().max(1.0)),
        );
        let width = key.width.map(f32::from_bits);
        if width.is_some() {
            buffer.set_wrap(if key.lines > 1 {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            });
            if key.lines <= 1 {
                buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
            }
        } else {
            buffer.set_wrap(Wrap::None);
        }
        buffer.set_size(width, None);
        let mut features = FontFeatures::new();
        features.enable(EVEN_DIGITS);
        let attributes = Attrs::new()
            .family(Family::Name(&self.family))
            .weight(Weight(key.weight))
            .font_features(features);
        let align = match key.align {
            Align::Start => cosmic_text::Align::Left,
            Align::Middle => cosmic_text::Align::Center,
            Align::End => cosmic_text::Align::Right,
        };
        let family = self.emoji.as_deref().filter(|family| !family.is_empty());
        let coloured = attributes
            .clone()
            .family(Family::Name(family.unwrap_or(&self.family)));
        let spans = parts.into_iter().map(|(part, is_emoji)| {
            let own = if is_emoji { &coloured } else { &attributes };
            (part, own.clone())
        });
        buffer.set_rich_text(spans, &attributes, Shaping::Advanced, width.map(|_| align));
        buffer.shape_until_scroll(&mut self.system, false);
        buffer
    }

    fn find(&mut self, text: &Text, width: f32, scale: f32) -> &mut Shaped {
        let whole = if text.lines > 1 {
            text.text.clone()
        } else {
            text.text.replace(['\n', '\r', '\t'], " ")
        };
        let mut key = Key {
            text: whole,
            size: (text.size * scale).to_bits(),
            weight: text.weight,
            width: None,
            lines: text.lines,
            align: Align::Start,
        };
        let width = (width * scale).ceil().max(1.0);
        let natural = self.get(&key);
        let line = (text.size * scale * LINE).round();
        if natural.width > width || natural.height > line * f32::from(text.lines) + 1.0 {
            key.width = Some(width.to_bits());
            key.align = text.align;
            self.get(&key);
        }
        self.shaped
            .get_mut(&key)
            .expect("the text was shaped just before")
    }

    fn get(&mut self, key: &Key) -> Size {
        if let Some(shaped) = self.shaped.get_mut(key) {
            shaped.used = true;
            return shaped.size;
        }
        let shaped = self.shape(key);
        let size = shaped.size;
        self.shaped.insert(key.clone(), shaped);
        size
    }

    pub(crate) fn measure(&mut self, text: &Text, width: f32, scale: f32) -> Size {
        let size = self.find(text, width, scale).size;
        Size::new(
            (size.width / scale).ceil().min(width.max(0.0)),
            (size.height / scale).ceil(),
        )
    }

    pub(crate) fn room(&mut self, text: &Text, width: f32, scale: f32) -> Size {
        let mut size = self.measure(text, width, scale);
        for other in &text.room {
            let other = Text {
                text: other.clone(),
                room: Vec::new(),
                ..*text
            };
            size.width = size.width.max(self.measure(&other, width, scale).width);
        }
        size
    }

    fn capital(&mut self, weight: u16) -> f32 {
        if let Some(capital) = self.capitals.get(&weight) {
            return *capital;
        }
        let buffer = self.shape_once(&Key {
            text: "H".into(),
            size: LETTER.to_bits(),
            weight,
            width: None,
            lines: 1,
            align: Align::Start,
        });
        let glyph = buffer.layout_runs().next();
        let glyph = glyph.and_then(|run| Some(run.glyphs.first()?.physical((0.0, 0.0), 1.0)));
        let image = glyph.and_then(|glyph| {
            let image = self.images.get_image(&mut self.system, glyph.cache_key);
            image.as_ref().map(|image| image.placement.top as f32)
        });
        let capital = image.map(|top| top / LETTER);
        let capital = capital.filter(|part| (0.3..1.2).contains(part));
        let capital = capital.unwrap_or(USUAL_CAPITAL);
        self.capitals.insert(weight, capital);
        capital
    }

    pub(crate) fn draw(&mut self, canvas: &mut Canvas<'_>, text: &Text, ink: Colour, area: Rect) {
        let scale = canvas.scale();
        let width = area.width;
        let is_narrow = width < text.size * NARROW;
        if is_narrow && self.measure(text, ENDLESS, scale).width > width.ceil() {
            return;
        }
        let capital = self.capital(text.weight) * text.size * scale;
        let shaped = self.find(text, width, scale);
        let across = (width * scale - shaped.size.width).max(0.0);
        let before = match text.align {
            Align::Middle if !shaped.is_placed => across / 2.0,
            Align::End if !shaped.is_placed => across,
            _ => 0.0,
        };
        let left = (area.x * scale + before).round();
        let above = (area.height * scale - shaped.size.height) / 2.0;
        let above = if text.lines > 1 {
            above.max(0.0)
        } else {
            above
        };
        let top = area.y * scale + above;
        let glyphs: Vec<_> = shaped
            .buffer
            .layout_runs()
            .flat_map(|run| {
                let base = (top + run.line_top + (run.line_height + capital) / 2.0).round();
                run.glyphs
                    .iter()
                    .map(move |glyph| glyph.physical((left, base), 1.0))
                    .collect::<Vec<_>>()
            })
            .collect();
        for glyph in glyphs {
            if let Some(image) = self.images.get_image(&mut self.system, glyph.cache_key) {
                canvas.glyph(image, glyph.x, glyph.y, ink);
            }
        }
    }

    pub fn cell(&mut self, size: f32) -> Size {
        let key = Key {
            text: "M".into(),
            size: size.to_bits(),
            weight: WEIGHTS[0],
            width: None,
            lines: 1,
            align: Align::Start,
        };
        self.get(&key);
        let buffer = &self.shaped[&key].buffer;
        let glyph = buffer.layout_runs().next();
        let glyph = glyph.and_then(|run| run.glyphs.first().cloned());
        let Some(glyph) = glyph else {
            return Size::new((size * 0.6).round(), (size * 1.25).ceil());
        };
        let font = self.system.get_font(glyph.font_id, glyph.font_weight);
        let height = font.map_or(size * 1.25, |font| {
            let metrics = font.as_swash().metrics(&[]).scale(size);
            metrics.ascent + metrics.descent + metrics.leading
        });
        Size::new(glyph.w.round().max(1.0), height.max(1.0))
    }

    pub fn width(&mut self, text: &str, (size, weight): (f32, u16)) -> f32 {
        let key = Key {
            text: text.to_owned(),
            size: size.to_bits(),
            weight,
            width: None,
            lines: 1,
            align: Align::Start,
        };
        self.get(&key).width
    }

    pub fn write(
        &mut self,
        canvas: &mut Canvas<'_>,
        text: &str,
        (size, weight): (f32, u16),
        ink: Colour,
        (x, y): (f32, f32),
        height: f32,
    ) {
        let text = Text {
            text: text.to_owned(),
            size,
            weight,
            colour: ink,
            lines: 1,
            align: Align::Start,
            room: Vec::new(),
        };
        let area = Rect::new(x, y, ENDLESS, height);
        self.draw(canvas, &text, ink, area);
    }

    pub fn sweep(&mut self) {
        self.shaped
            .retain(|_, shaped| std::mem::replace(&mut shaped.used, false));
        if self.images.image_cache.len() > MOST_IMAGES {
            self.forget_images();
        }
    }

    pub fn forget_images(&mut self) {
        self.images = SwashCache::new();
    }
}

fn weight_of(weight: u16) -> &'static str {
    match weight {
        0..=450 => "regular",
        451..=650 => "semibold",
        _ => "bold",
    }
}
