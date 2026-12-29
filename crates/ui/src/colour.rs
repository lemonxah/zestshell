#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Colour {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl Colour {
    pub const NONE: Self = Self::new(0, 0, 0, 0);

    pub const fn new(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        let digits = text
            .trim()
            .strip_prefix('#')
            .filter(|digits| digits.is_ascii())?;
        let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
        let alpha = match digits.len() {
            6 => 255,
            8 => part(6)?,
            _ => return None,
        };
        Some(Self::new(part(0)?, part(2)?, part(4)?, alpha))
    }

    pub fn fade(self, by: f32) -> Self {
        Self {
            alpha: (f32::from(self.alpha) * by.clamp(0.0, 1.0)).round() as u8,
            ..self
        }
    }

    pub fn mix(self, other: Self, part: f32) -> Self {
        let part = part.clamp(0.0, 1.0);
        let mix = |one: u8, two: u8| {
            (f32::from(one) + (f32::from(two) - f32::from(one)) * part).round() as u8
        };
        Self {
            red: mix(self.red, other.red),
            green: mix(self.green, other.green),
            blue: mix(self.blue, other.blue),
            alpha: mix(self.alpha, other.alpha),
        }
    }

    pub fn lightness(self) -> f32 {
        let part = |value: u8, weight: f32| f32::from(value) / 255.0 * weight;
        part(self.red, 0.2126) + part(self.green, 0.7152) + part(self.blue, 0.0722)
    }

    pub(crate) fn skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.red, self.green, self.blue, self.alpha)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Plain(Colour),
    Across(Colour, Colour),
    Down(Colour, Colour),
}

impl Fill {
    pub fn fade(self, by: f32) -> Self {
        match self {
            Self::Plain(one) => Self::Plain(one.fade(by)),
            Self::Across(one, two) => Self::Across(one.fade(by), two.fade(by)),
            Self::Down(one, two) => Self::Down(one.fade(by), two.fade(by)),
        }
    }

    fn ends(self) -> (Colour, Colour) {
        match self {
            Self::Plain(one) => (one, one),
            Self::Across(one, two) | Self::Down(one, two) => (one, two),
        }
    }

    pub fn mix(self, other: Self, part: f32) -> Self {
        let (from, to) = (self.ends(), other.ends());
        let (one, two) = (from.0.mix(to.0, part), from.1.mix(to.1, part));
        match (self, other) {
            (Self::Plain(_), Self::Plain(_)) => Self::Plain(one),
            (Self::Down(..), _) | (Self::Plain(_), Self::Down(..)) => Self::Down(one, two),
            _ => Self::Across(one, two),
        }
    }
}

impl From<Colour> for Fill {
    fn from(colour: Colour) -> Self {
        Self::Plain(colour)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_with_and_without_alpha() {
        assert_eq!(Colour::read("#010203"), Some(Colour::new(1, 2, 3, 255)));
        assert_eq!(Colour::read("#01020304"), Some(Colour::new(1, 2, 3, 4)));
        for wrong in ["010203", "#0102", "#01020g", "#ééé"] {
            assert_eq!(Colour::read(wrong), None);
        }
    }

    #[test]
    fn colours_are_mixed() {
        let half = Colour::new(0, 0, 0, 255).mix(Colour::new(100, 200, 50, 255), 0.5);
        assert_eq!(half, Colour::new(50, 100, 25, 255));
        assert_eq!(half.fade(0.5).alpha, 128);
    }
}
