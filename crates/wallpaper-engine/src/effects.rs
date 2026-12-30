use crate::gas::Gas;
use crate::geometry::{Area, Size};
use crate::random::Random;
use crate::sparks::Sparks;
use crate::water::{self, Water};
use crate::weather::{self, Sprite, Weather};
use serde::{Deserialize, Serialize};
use std::time::Instant;

const LONGEST: f32 = 0.05;
const MOST_STEPS: usize = 8;
const GAS_PAUSE: f32 = 0.011;
const WAKE: f32 = 9.0;
const PUFF: f32 = 46.0;
const FASTEST_PUFF: f32 = 1500.0;

pub type Tints = [[f32; 3]; 3];

const USUAL_TINTS: Tints = [[0.55, 0.77, 1.0], [0.78, 0.71, 0.82], [0.91, 0.92, 0.93]];

pub fn tints(
    accent: [f32; 3],
    second: Option<[f32; 3]>,
    danger: [f32; 3],
    text: [f32; 3],
) -> Tints {
    let mix = |other: [f32; 3], part: f32| {
        std::array::from_fn(|at| accent[at] + (other[at] - accent[at]) * part)
    };
    [
        accent,
        second.unwrap_or_else(|| mix(danger, 0.7)),
        mix(text, 0.6),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Falling {
    #[default]
    None,
    Leaves,
    Petals,
    Roses,
    Blossoms,
    Bamboo,
    Feathers,
    Seeds,
    Butterflies,
    Bubbles,
    Snow,
    Rain,
    Fireflies,
}

impl Falling {
    pub const ALL: [Self; 13] = [
        Self::None,
        Self::Leaves,
        Self::Petals,
        Self::Roses,
        Self::Blossoms,
        Self::Bamboo,
        Self::Feathers,
        Self::Seeds,
        Self::Butterflies,
        Self::Bubbles,
        Self::Snow,
        Self::Rain,
        Self::Fireflies,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Leaves => "leaves",
            Self::Petals => "petals",
            Self::Roses => "roses",
            Self::Blossoms => "blossoms",
            Self::Bamboo => "bamboo",
            Self::Feathers => "feathers",
            Self::Seeds => "seeds",
            Self::Butterflies => "butterflies",
            Self::Bubbles => "bubbles",
            Self::Snow => "snow",
            Self::Rain => "rain",
            Self::Fireflies => "fireflies",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Nothing",
            Self::Leaves => "Leaves",
            Self::Petals => "Cherry petals",
            Self::Roses => "Rose petals",
            Self::Blossoms => "Blossoms",
            Self::Bamboo => "Bamboo leaves",
            Self::Feathers => "Feathers",
            Self::Seeds => "Flying seeds",
            Self::Butterflies => "Butterflies",
            Self::Bubbles => "Soap bubbles",
            Self::Snow => "Snow",
            Self::Rain => "Rain",
            Self::Fireflies => "Fireflies",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.name() == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    pub ripples: bool,
    pub gas: bool,
    pub particles: bool,
    pub falling: Falling,
    pub amount: f32,
    pub wind: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ripples: false,
            gas: false,
            particles: false,
            falling: Falling::None,
            amount: 1.0,
            wind: 1.0,
        }
    }
}

impl Settings {
    pub fn is_active(self) -> bool {
        self.ripples || self.gas || self.particles || self.falling != Falling::None
    }

    #[must_use]
    pub fn checked(self) -> Self {
        let within = |value: f32, most: f32| {
            if value.is_finite() {
                value.clamp(0.0, most)
            } else {
                1.0
            }
        };
        Self {
            amount: within(self.amount, 4.0),
            wind: within(self.wind, 3.0),
            ..self
        }
    }
}

pub struct Effects {
    pub settings: Settings,
    desk: Size,
    tints: Tints,
    water: Option<Water>,
    gas: Option<Gas>,
    sparks: Option<Sparks>,
    weather: Option<Weather>,
    way: f32,
    random: Random,
    pointer: Option<([f32; 2], Instant)>,
    last: Option<Instant>,
    left: f32,
    gas_left: f32,
    has_new_gas: bool,
    drops: f32,
}

impl Effects {
    pub fn new(settings: Settings, desk: Size, seed: u64) -> Self {
        let settings = settings.checked();
        Self {
            settings,
            desk,
            tints: USUAL_TINTS,
            water: settings.ripples.then(|| Water::new(desk)),
            gas: settings.gas.then(|| Gas::new(desk)),
            sparks: settings
                .particles
                .then(|| Sparks::new(settings.amount, seed)),
            way: 0.0,
            weather: Weather::new(settings.falling, desk, settings.amount, settings.wind, seed),
            random: Random::new(seed),
            pointer: None,
            last: None,
            left: 0.0,
            gas_left: 0.0,
            has_new_gas: false,
            drops: 0.0,
        }
    }

    pub fn desk(&self) -> Size {
        self.desk
    }

    pub fn paint(&mut self, tints: Tints) {
        self.tints = tints;
    }

    fn smoke(&self) -> [f32; 2] {
        let share = 0.5 + 0.5 * (self.way / 240.0).sin();
        [share, 1.0 - share].map(|part| part * 0.36 * self.settings.amount)
    }

    pub fn point(&mut self, at: [f32; 2], now: Instant) {
        let before = self.pointer.replace((at, now));
        let Some((from, then)) = before else {
            return;
        };
        let seconds = now.saturating_duration_since(then).as_secs_f32();
        let way = [at[0] - from[0], at[1] - from[1]];
        let far = way[0].hypot(way[1]);
        if far < 0.5 || seconds > 0.25 {
            return;
        }
        let speed = way.map(|along| along / seconds.max(0.004));
        if let Some(weather) = &mut self.weather {
            weather.blow(at, speed);
        }
        self.way += far;
        let smoke = self.smoke();
        if let Some(gas) = &mut self.gas {
            let fast = speed[0].hypot(speed[1]);
            let push = speed.map(|along| along * 0.5 * (FASTEST_PUFF / fast).min(1.0));
            let count = (far / WAKE).ceil().clamp(1.0, 80.0);
            let smoke = smoke.map(|part| part * far / count / WAKE);
            for step in 1..=count as usize {
                let part = step as f32 / count;
                let at = [from[0] + way[0] * part, from[1] + way[1] * part];
                gas.puff(at, PUFF, smoke, |_| push);
            }
        }
        if let Some(sparks) = &mut self.sparks {
            sparks.trail(from, way, speed);
        }
        if let Some(water) = &mut self.water {
            let depth = 0.035 + 0.10 * (speed[0].hypot(speed[1]) / 1800.0).min(1.0);
            let count = (far / WAKE).ceil().clamp(1.0, 40.0);
            for step in 1..=count as usize {
                let part = step as f32 / count;
                water.press(
                    [from[0] + way[0] * part, from[1] + way[1] * part],
                    20.0,
                    depth,
                );
            }
        }
    }

    pub fn leave(&mut self) {
        self.pointer = None;
    }

    pub fn press(&mut self, at: [f32; 2]) {
        if let Some(water) = &mut self.water {
            water.press(at, 44.0, 1.0);
        }
        let smoke = self.smoke().map(|part| part * 5.0);
        if let Some(gas) = &mut self.gas {
            gas.puff(at, 80.0, smoke, |away| away.map(|along| along * 700.0));
        }
        if let Some(sparks) = &mut self.sparks {
            sparks.burst(at);
        }
    }

    pub fn moves(&self) -> bool {
        self.weather.is_some()
            || self.has_waves()
            || self.has_gas()
            || self.sparks.as_ref().is_some_and(Sparks::moves)
    }

    pub fn has_drawings(&self) -> bool {
        self.weather.as_ref().is_some_and(Weather::has_drawings)
    }

    pub fn has_gas(&self) -> bool {
        self.gas.as_ref().is_some_and(Gas::moves)
    }

    pub fn has_new_gas(&self) -> bool {
        self.has_new_gas && self.has_gas()
    }

    pub fn gas_area(&self) -> Option<Area> {
        self.gas.as_ref()?.seen()
    }

    pub fn wave_area(&self) -> Option<Area> {
        self.water.as_ref()?.seen()
    }

    pub fn has_waves(&self) -> bool {
        self.water.as_ref().is_some_and(Water::moves)
    }

    pub fn rest(&mut self) {
        self.last = None;
    }

    pub fn advance(&mut self, now: Instant) {
        let seconds = self.last.replace(now).map_or(1.0 / 60.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        });
        let seconds = seconds.min(LONGEST);
        if let Some(weather) = &mut self.weather {
            weather.step(seconds);
        }
        self.gas_left += seconds;
        self.has_new_gas = self.gas_left >= GAS_PAUSE;
        if self.has_new_gas {
            let seconds = std::mem::take(&mut self.gas_left).min(LONGEST);
            if let Some(gas) = &mut self.gas {
                gas.step(seconds);
            }
        }
        if let Some(sparks) = &mut self.sparks {
            sparks.step(seconds, self.gas.as_ref());
        }
        let Some(water) = &mut self.water else {
            return;
        };
        if self.settings.falling == Falling::Rain {
            let screens = self.desk.width * self.desk.height / (1920.0 * 1080.0);
            self.drops += seconds * 14.0 * screens * self.settings.amount;
            while self.drops >= 1.0 {
                self.drops -= 1.0;
                let at = [
                    self.random.between(0.0, self.desk.width),
                    self.random.between(0.0, self.desk.height),
                ];
                water.press(at, 13.0, self.random.between(0.2, 0.5));
            }
        }
        self.left += seconds;
        for _ in 0..MOST_STEPS {
            if self.left < water::PAUSE {
                break;
            }
            self.left -= water::PAUSE;
            water.step();
        }
        self.left = self.left.min(water::PAUSE);
    }

    pub fn grid(&self) -> Option<(u32, u32)> {
        let water = self.water.as_ref()?;
        Some((water.columns as u32, water.rows as u32))
    }

    pub fn heights(&self, bytes: &mut Vec<u8>) {
        match &self.water {
            Some(water) => water.heights(bytes),
            None => bytes.clear(),
        }
    }

    pub fn spot(&self, area: Area) -> [f32; 4] {
        self.water.as_ref().map_or([0.0, 0.0, 1.0, 1.0], |water| {
            area.part_of(Size::new(
                water.columns as f32 * water.cell,
                water.rows as f32 * water.cell,
            ))
        })
    }

    pub fn gas_grid(&self) -> Option<(u32, u32)> {
        let gas = self.gas.as_ref()?;
        Some((gas.columns as u32, gas.rows as u32))
    }

    pub fn gas_colours(&self, bytes: &mut Vec<u8>) {
        match &self.gas {
            Some(gas) => gas.colours([self.tints[0], self.tints[1]], bytes),
            None => bytes.clear(),
        }
    }

    pub fn gas_spot(&self, area: Area) -> [f32; 4] {
        self.gas.as_ref().map_or([0.0, 0.0, 1.0, 1.0], |gas| {
            area.part_of(Size::new(
                gas.columns as f32 * gas.cell,
                gas.rows as f32 * gas.cell,
            ))
        })
    }

    pub fn slope(&self, at: [f32; 2]) -> [f32; 2] {
        self.water
            .as_ref()
            .map_or([0.0; 2], |water| water.slope(at))
    }

    pub fn gas_colour(&self, at: [f32; 2]) -> [f32; 4] {
        let tints = [self.tints[0], self.tints[1]];
        self.gas
            .as_ref()
            .map_or([0.0; 4], |gas| gas.colour(at, tints))
    }

    pub fn all_sprites(&self) -> impl Iterator<Item = Sprite> {
        let weather = self.weather.iter().flat_map(Weather::sprites);
        let sparks = self.sparks.iter();
        weather.chain(sparks.flat_map(|sparks| sparks.sprites(self.tints)))
    }

    pub fn sprites(&self, area: Area, bytes: &mut Vec<u8>) -> u32 {
        bytes.clear();
        let mut count = 0;
        if let Some(weather) = &self.weather {
            count += weather::write(weather.sprites(), area, bytes);
        }
        if let Some(sparks) = &self.sparks {
            count += weather::write(sparks.sprites(self.tints), area, bytes);
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const DESK: Size = Size::new(1920.0, 1080.0);

    fn effects(ripples: bool, falling: Falling) -> Effects {
        let settings = Settings {
            ripples,
            falling,
            ..Settings::default()
        };
        Effects::new(settings, DESK, 1)
    }

    #[test]
    fn water_moves_with_the_pointer_and_rests_again() {
        let mut effects = effects(true, Falling::None);
        let mut now = Instant::now();
        assert!(!effects.moves());
        effects.point([500.0, 500.0], now);
        assert!(!effects.moves());
        now += Duration::from_millis(10);
        effects.point([540.0, 500.0], now);
        assert!(effects.has_waves());
        for _ in 0..3000 {
            now += Duration::from_millis(16);
            effects.advance(now);
        }
        assert!(!effects.moves());
    }

    #[test]
    fn the_pointer_leaves_gas_and_particles_that_vanish() {
        let settings = Settings {
            gas: true,
            particles: true,
            ..Settings::default()
        };
        assert!(settings.is_active());
        let mut effects = Effects::new(settings, DESK, 1);
        effects.paint([[1.0, 0.0, 0.0]; 3]);
        let mut now = Instant::now();
        assert!(!effects.moves());
        for step in 0..12 {
            now += Duration::from_millis(8);
            effects.point([500.0 + 20.0 * step as f32, 500.0], now);
        }
        assert!(effects.has_gas());
        let mut bytes = Vec::new();
        assert!(effects.sprites(Area::of(DESK), &mut bytes) > 5);
        let (columns, rows) = effects.gas_grid().unwrap();
        effects.gas_colours(&mut bytes);
        assert_eq!(bytes.len(), (columns * rows * 8) as usize);
        assert!(bytes.iter().any(|byte| *byte != 0));
        for _ in 0..1200 {
            now += Duration::from_millis(16);
            effects.advance(now);
        }
        assert!(!effects.moves());
    }

    #[test]
    fn a_pointer_that_comes_back_elsewhere_draws_no_line() {
        let mut effects = effects(true, Falling::None);
        let now = Instant::now();
        effects.point([10.0, 10.0], now);
        effects.leave();
        effects.point([1500.0, 900.0], now + Duration::from_millis(5));
        assert!(!effects.moves());
    }

    #[test]
    fn rain_falls_into_the_water() {
        let mut effects = effects(true, Falling::Rain);
        let now = Instant::now();
        for step in 0..30 {
            effects.advance(now + Duration::from_millis(16 * step));
        }
        assert!(effects.has_waves());
    }

    #[test]
    fn wrong_settings_are_brought_into_range() {
        let settings = Settings {
            amount: f32::NAN,
            wind: 99.0,
            ..Settings::default()
        }
        .checked();
        assert_eq!((settings.amount, settings.wind), (1.0, 3.0));
    }

    #[test]
    fn a_missing_second_colour_is_mixed() {
        let (red, blue, white) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0; 3]);
        assert_eq!(tints(red, Some(white), blue, white)[1], white);
        let mixed = tints(red, None, blue, white);
        assert_eq!(mixed[0], red);
        assert!(mixed[1][2] > mixed[1][0] && mixed[2][1] > 0.5);
    }

    #[test]
    fn names_are_read_back() {
        for falling in Falling::ALL {
            assert_eq!(Falling::named(falling.name()), Some(falling));
        }
        assert_eq!(Falling::named("hail"), None);
    }
}
