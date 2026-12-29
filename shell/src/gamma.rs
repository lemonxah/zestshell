use std::fs::File;
use std::io::{Seek, Write};

pub const PLAIN: f32 = 6500.0;

fn part(value: f32) -> f32 {
    (value / 255.0).clamp(0.0, 1.0)
}

fn white(temperature: f32) -> [f32; 3] {
    if temperature >= PLAIN {
        return [1.0; 3];
    }
    let at = (temperature / 100.0).max(10.0);
    let green = part(99.470_8 * at.ln() - 161.119_57);
    let blue = if at <= 19.0 {
        0.0
    } else {
        part(138.517_73 * (at - 10.0).ln() - 305.044_8)
    };
    let end = [
        1.0,
        part(99.470_8 * 65.0_f32.ln() - 161.119_57),
        part(138.517_73 * 55.0_f32.ln() - 305.044_8),
    ];
    [1.0, (green / end[1]).min(1.0), (blue / end[2]).min(1.0)]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shade {
    pub temperature: f32,
    pub light: f32,
}

impl Default for Shade {
    fn default() -> Self {
        Self {
            temperature: PLAIN,
            light: 1.0,
        }
    }
}

impl Shade {
    pub fn is_plain(&self) -> bool {
        self.temperature >= PLAIN && self.light >= 1.0
    }

    pub fn ramp(&self, size: usize) -> Vec<u16> {
        let last = size.saturating_sub(1).max(1) as f32;
        let light = self.light.clamp(0.1, 1.0);
        white(self.temperature)
            .into_iter()
            .flat_map(|most| {
                (0..size).map(move |at| {
                    let value = at as f32 / last * most * light;
                    (value * f32::from(u16::MAX)).round() as u16
                })
            })
            .collect()
    }

    pub fn file(&self, size: usize) -> std::io::Result<File> {
        let flags = rustix::fs::MemfdFlags::CLOEXEC;
        let mut file: File = rustix::fs::memfd_create("zestshell-gamma", flags)?.into();
        let bytes: Vec<u8> = self
            .ramp(size)
            .into_iter()
            .flat_map(u16::to_ne_bytes)
            .collect();
        file.write_all(&bytes)?;
        file.rewind()?;
        Ok(file)
    }

    pub fn towards(&self, goal: Self, step: f32) -> Self {
        let near = |from: f32, to: f32, most: f32| from + (to - from).clamp(-most, most);
        Self {
            temperature: near(self.temperature, goal.temperature, step * 5000.0),
            light: near(self.light, goal.light, step),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_plain_ramp_changes_nothing() {
        let ramp = Shade::default().ramp(256);
        assert_eq!(ramp.len(), 768);
        for colour in ramp.chunks(256) {
            assert_eq!((colour[0], colour[255]), (0, u16::MAX));
            assert_eq!(colour[1], 257);
        }
    }

    #[test]
    fn warm_light_has_less_blue_than_green_than_red() {
        let mut before = 1.0;
        for temperature in [6000.0, 4500.0, 3000.0, 2000.0] {
            let [red, green, blue] = white(temperature);
            assert!(
                red > green && green > blue && blue < before,
                "{temperature}"
            );
            before = blue;
        }
        assert_eq!(white(1500.0)[2], 0.0);
        let dark = Shade {
            light: 0.0,
            ..Shade::default()
        };
        assert!(dark.ramp(2)[1] > 6000);
    }

    #[test]
    fn a_change_goes_in_steps_and_ends_at_the_goal() {
        let goal = Shade {
            temperature: 3000.0,
            light: 0.6,
        };
        let mut shade = Shade::default();
        let mut steps = 0;
        while shade != goal {
            shade = shade.towards(goal, 0.05);
            steps += 1;
        }
        assert_eq!(steps, 14);
    }

    #[test]
    fn the_file_starts_at_its_first_byte() {
        let mut bytes = Vec::new();
        let mut file = Shade::default().file(1024).unwrap();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), 1024 * 3 * 2);
    }
}
