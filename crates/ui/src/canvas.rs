use crate::colour::{Colour, Fill};
use crate::icon::Icon;
use crate::node::Rect;
use crate::picture::Picture;
use cosmic_text::{SwashContent, SwashImage};
use tiny_skia::{
    BlendMode, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Paint,
    Path, PathBuilder, Pattern, PixmapMut, Point, Shader, SpreadMode, Stroke, Transform,
};

const CURVE: f32 = 0.552_284_8;

pub struct Canvas<'a> {
    data: &'a mut [u8],
    width: u32,
    height: u32,
    top: u32,
    scale: f32,
    alpha: f32,
}

fn rounded(rect: Rect, radius: f32) -> Option<Path> {
    let radius = radius.min(rect.width / 2.0).min(rect.height / 2.0).max(0.0);
    let mut path = PathBuilder::new();
    if radius < 0.5 {
        path.push_rect(tiny_skia::Rect::from_xywh(
            rect.x,
            rect.y,
            rect.width,
            rect.height,
        )?);
        return path.finish();
    }
    let (left, top) = (rect.x, rect.y);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    let bend = radius * (1.0 - CURVE);
    path.move_to(left + radius, top);
    path.line_to(right - radius, top);
    path.cubic_to(right - bend, top, right, top + bend, right, top + radius);
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - bend,
        right - bend,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(left + radius, bottom);
    path.cubic_to(
        left + bend,
        bottom,
        left,
        bottom - bend,
        left,
        bottom - radius,
    );
    path.line_to(left, top + radius);
    path.cubic_to(left, top + bend, left + bend, top, left + radius, top);
    path.close();
    path.finish()
}

fn arc(middle: (f32, f32), radius: f32, part: f32) -> Option<Path> {
    let part = part.clamp(0.0, 1.0);
    let steps = (part * 48.0).ceil().max(1.0) as usize;
    let mut path = PathBuilder::new();
    for step in 0..=steps {
        let angle = std::f32::consts::TAU * part * step as f32 / steps as f32;
        let (sine, cosine) = angle.sin_cos();
        let (x, y) = (middle.0 + radius * sine, middle.1 - radius * cosine);
        if step == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.finish()
}

impl<'a> Canvas<'a> {
    pub fn new(data: &'a mut [u8], width: u32, height: u32, scale: f32) -> Option<Self> {
        let size = width as usize * height as usize * 4;
        (width > 0 && height > 0 && data.len() >= size).then(|| Self {
            data: &mut data[..size],
            width,
            height,
            top: 0,
            scale,
            alpha: 1.0,
        })
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub(crate) fn set_alpha(&mut self, alpha: f32) {
        self.alpha = alpha.clamp(0.0, 1.0);
    }

    fn faded(&self, colour: Colour) -> Colour {
        if self.alpha < 1.0 {
            colour.fade(self.alpha)
        } else {
            colour
        }
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    pub fn band(&mut self, from: f32, to: f32) -> Option<Canvas<'_>> {
        let first = ((from * self.scale).round().max(0.0) as u32)
            .saturating_sub(self.top)
            .min(self.height);
        let last = ((to * self.scale).round().max(0.0) as u32)
            .saturating_sub(self.top)
            .min(self.height);
        if last <= first {
            return None;
        }
        let row = self.width as usize * 4;
        Some(Canvas {
            data: &mut self.data[first as usize * row..last as usize * row],
            width: self.width,
            height: last - first,
            top: self.top + first,
            scale: self.scale,
            alpha: self.alpha,
        })
    }

    fn snapped(&self, rect: Rect) -> Rect {
        let left = (rect.x * self.scale).round();
        let top = (rect.y * self.scale).round();
        Rect {
            x: left,
            y: top - self.top as f32,
            width: ((rect.x + rect.width) * self.scale).round() - left,
            height: ((rect.y + rect.height) * self.scale).round() - top,
        }
    }

    fn pixels(&mut self) -> Option<PixmapMut<'_>> {
        PixmapMut::from_bytes(self.data, self.width, self.height)
    }

    pub fn fill(&mut self, rect: Rect, radius: f32, fill: Fill) {
        let rect = self.snapped(rect);
        if rect.width < 1.0 || rect.height < 1.0 {
            return;
        }
        let gradient = |one: Colour, two: Colour, end: Point| {
            LinearGradient::new(
                Point::from_xy(rect.x, rect.y),
                end,
                vec![
                    GradientStop::new(0.0, one.skia()),
                    GradientStop::new(1.0, two.skia()),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            )
            .unwrap_or_else(|| Shader::SolidColor(one.skia()))
        };
        let fill = if self.alpha < 1.0 {
            fill.fade(self.alpha)
        } else {
            fill
        };
        let shader = match fill {
            Fill::Plain(colour) if colour.alpha == 0 => return,
            Fill::Plain(colour) => Shader::SolidColor(colour.skia()),
            Fill::Across(one, two) => {
                gradient(one, two, Point::from_xy(rect.x + rect.width, rect.y))
            }
            Fill::Down(one, two) => {
                gradient(one, two, Point::from_xy(rect.x, rect.y + rect.height))
            }
        };
        let radius = radius * self.scale;
        let paint = Paint {
            shader,
            anti_alias: radius >= 0.5,
            ..Paint::default()
        };
        if let (Some(path), Some(mut pixels)) = (rounded(rect, radius), self.pixels()) {
            pixels.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    pub fn border(&mut self, rect: Rect, radius: f32, colour: Colour, width: f32) {
        let rect = self.snapped(rect);
        let width = (width * self.scale).round().max(1.0);
        let inner = Rect {
            x: rect.x + width / 2.0,
            y: rect.y + width / 2.0,
            width: rect.width - width,
            height: rect.height - width,
        };
        if inner.width <= 0.0 || inner.height <= 0.0 || colour.alpha == 0 {
            return;
        }
        let radius = (radius * self.scale - width / 2.0).max(0.0);
        if let Some(path) = rounded(inner, radius) {
            self.line(&path, colour, width, Transform::identity());
        }
    }

    pub fn glow(&mut self, rect: Rect, radius: f32, colour: Colour, size: f32) {
        let rect = self.snapped(rect);
        let size = size * self.scale;
        let colour = self.faded(colour);
        if rect.width < 1.0 || rect.height < 1.0 || size < 1.0 || colour.alpha == 0 {
            return;
        }
        let radius = (radius * self.scale).min(rect.width.min(rect.height) / 2.0);
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        let within = |at: f32, most: u32| at.clamp(0.0, most as f32) as u32;
        let rows = within(rect.y - size, self.height)..within((bottom + size).ceil(), self.height);
        let ends = [
            within(rect.x - size, self.width),
            within(rect.x, self.width),
            within(right, self.width),
            within((right + size).ceil(), self.width),
        ];
        let part = |channel: u8| f32::from(channel) / 255.0;
        let own = [colour.red, colour.green, colour.blue, 255].map(part);
        let strength = part(colour.alpha);
        for row in rows {
            let y = row as f32 + 0.5;
            let is_beside = y > rect.y + radius && y < bottom - radius;
            let columns = if is_beside {
                [ends[0]..ends[1], ends[2]..ends[3]]
            } else {
                [ends[0]..ends[3], 0..0]
            };
            let high = (y - (rect.y + bottom) / 2.0).abs() - rect.height / 2.0 + radius;
            for column in columns.into_iter().flatten() {
                let x = column as f32 + 0.5;
                let wide = (x - (rect.x + right) / 2.0).abs() - rect.width / 2.0 + radius;
                let corner = wide.max(0.0).hypot(high.max(0.0));
                let away = corner + wide.max(high).min(0.0) - radius;
                if away <= 0.0 || away >= size {
                    continue;
                }
                let alpha = strength * (1.0 - away / size).powi(2) * away.min(1.0);
                let at = (row as usize * self.width as usize + column as usize) * 4;
                for (byte, own) in self.data[at..at + 4].iter_mut().zip(own) {
                    let mixed = own * alpha + part(*byte) * (1.0 - alpha);
                    *byte = (mixed * 255.0).round() as u8;
                }
            }
        }
    }

    fn line(&mut self, path: &Path, colour: Colour, width: f32, transform: Transform) {
        let paint = Paint {
            shader: Shader::SolidColor(self.faded(colour).skia()),
            anti_alias: true,
            ..Paint::default()
        };
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(mut pixels) = self.pixels() {
            pixels.stroke_path(path, &paint, &stroke, transform, None);
        }
    }

    pub fn trail(&mut self, points: &[(f32, f32)], colour: Colour, width: f32) {
        let place = |(x, y): (f32, f32)| (x * self.scale, y * self.scale - self.top as f32);
        let Some((x, y)) = points.first().copied().map(place) else {
            return;
        };
        let mut path = PathBuilder::new();
        path.move_to(x, y);
        if points.len() == 1 {
            path.line_to(x + 0.01, y);
        }
        for (x, y) in points[1..].iter().copied().map(place) {
            path.line_to(x, y);
        }
        if let Some(path) = path.finish() {
            self.line(&path, colour, width * self.scale, Transform::identity());
        }
    }

    pub fn icon(&mut self, rect: Rect, icon: Icon, colour: Colour, width: f32) {
        let rect = self.snapped(rect);
        let scale = rect.width.min(rect.height) / Icon::SIDE;
        if scale <= 0.0 {
            return;
        }
        if let Some(path) = icon.outline() {
            let transform = Transform::from_row(scale, 0.0, 0.0, scale, rect.x, rect.y);
            self.line(&path, colour, width, transform);
        }
    }

    pub fn ring(&mut self, rect: Rect, part: f32, colour: Colour, back: Colour, width: f32) {
        let rect = self.snapped(rect);
        let width = width * self.scale;
        let radius = (rect.width.min(rect.height) - width) / 2.0;
        if radius <= 0.0 {
            return;
        }
        let middle = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        for (part, colour) in [(1.0, back), (part, colour)] {
            if part > 0.004
                && let Some(path) = arc(middle, radius, part)
            {
                self.line(&path, colour, width, Transform::identity());
            }
        }
    }

    pub fn picture(&mut self, rect: Rect, radius: f32, picture: &Picture, covers: bool) {
        let mut rect = self.snapped(rect);
        let size = (picture.width() as f32, picture.height() as f32);
        let by = (rect.width / size.0, rect.height / size.1);
        let scale = if covers {
            by.0.max(by.1)
        } else {
            by.0.min(by.1)
        };
        if scale <= 0.0 {
            return;
        }
        let (width, height) = ((size.0 * scale).round(), (size.1 * scale).round());
        let x = (rect.x + (rect.width - width) / 2.0).round();
        let y = (rect.y + (rect.height - height) / 2.0).round();
        if !covers {
            rect = Rect {
                x,
                y,
                width,
                height,
            };
        }
        let quality = if (scale - 1.0).abs() < 0.001 {
            FilterQuality::Nearest
        } else {
            FilterQuality::Bilinear
        };
        let radius = radius * self.scale;
        let paint = Paint {
            shader: Pattern::new(
                picture.pixels(),
                SpreadMode::Pad,
                quality,
                self.alpha,
                Transform::from_row(scale, 0.0, 0.0, scale, x, y),
            ),
            blend_mode: BlendMode::SourceOver,
            anti_alias: radius >= 0.5,
            ..Paint::default()
        };
        if let (Some(path), Some(mut pixels)) = (rounded(rect, radius), self.pixels()) {
            pixels.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    pub(crate) fn glyph(&mut self, image: &SwashImage, x: i32, y: i32, colour: Colour) {
        let left = x + image.placement.left;
        let top = y - image.placement.top - self.top as i32;
        let wide = image.placement.width as i32;
        let columns = (-left).max(0)..wide.min(self.width as i32 - left);
        if columns.is_empty() {
            return;
        }
        let parts = match image.content {
            SwashContent::Mask => 1,
            _ => 4,
        };
        let colour = self.faded(colour);
        let ink = [colour.red, colour.green, colour.blue].map(u32::from);
        for row in 0..image.placement.height as i32 {
            let line = top + row;
            if line < 0 || line >= self.height as i32 {
                continue;
            }
            for column in columns.clone() {
                let from = (row * wide + column) as usize * parts;
                let to = (line as usize * self.width as usize + (left + column) as usize) * 4;
                let Some(source) = image.data.get(from..from + parts) else {
                    return;
                };
                let (paint, alpha) = if parts == 1 {
                    let alpha = u32::from(source[0]) * u32::from(colour.alpha) / 255;
                    (ink.map(|part| part * alpha / 255), alpha)
                } else {
                    let alpha = u32::from(source[3]) * u32::from(colour.alpha) / 255;
                    let fade = u32::from(colour.alpha);
                    let part = |at: usize| u32::from(source[at]) * fade / 255;
                    if image.content == SwashContent::Color {
                        ([part(0), part(1), part(2)], alpha)
                    } else {
                        (ink.map(|part| part * alpha / 255), alpha)
                    }
                };
                if alpha == 0 {
                    continue;
                }
                let rest = 255 - alpha;
                let place = &mut self.data[to..to + 4];
                for (value, paint) in place.iter_mut().zip(paint) {
                    *value = (paint + (u32::from(*value) * rest + 127) / 255).min(255) as u8;
                }
                place[3] = (alpha + (u32::from(place[3]) * rest + 127) / 255).min(255) as u8;
            }
        }
    }
}
