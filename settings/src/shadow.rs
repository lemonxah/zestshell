use crate::app::Message;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{Renderer as _, renderer};
use iced::{Element, Length, Rectangle, Renderer, Shadow, Size, Theme, border, mouse};

fn covers(shadow: Shadow) -> Vec<f32> {
    let blur = shadow.blur_radius;
    let cover = |away: f32| {
        let part = (away + blur) / (2.0 * blur);
        shadow.color.a * (1.0 - part * part * (3.0 - 2.0 * part))
    };
    let rings = blur as usize;
    let wanted = |ring: usize| match ring {
        0 => cover(0.0),
        ring if ring <= rings => cover(ring as f32 - 0.5),
        _ => 0.0,
    };
    (0..=rings)
        .map(|ring| 1.0 - (1.0 - wanted(ring)) / (1.0 - wanted(ring + 1)))
        .collect()
}

pub fn cast(renderer: &mut Renderer, area: Rectangle, round: f32, shadow: Shadow) {
    for (ring, cover) in covers(shadow).into_iter().enumerate().rev() {
        let by = ring as f32;
        let quad = renderer::Quad {
            bounds: (area + shadow.offset).expand(by),
            border: border::rounded(round + by),
            ..renderer::Quad::default()
        };
        renderer.fill_quad(quad, shadow.color.scale_alpha(cover / shadow.color.a));
    }
}

struct Below {
    round: f32,
    shadow: Shadow,
}

pub fn below<'a>(round: f32, shadow: Shadow) -> Element<'a, Message> {
    Element::new(Below { round, shadow })
}

impl Widget<Message, Theme, Renderer> for Below {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        cast(renderer, layout.bounds(), self.round, self.shadow);
    }
}

#[cfg(test)]
mod tests {
    use super::covers;
    use iced::{Color, Shadow, Vector};

    #[test]
    fn rings_on_top_of_each_other_fade_out_evenly() {
        let shadow = Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            offset: Vector::ZERO,
            blur_radius: 16.0,
        };
        let covers = covers(shadow);
        assert_eq!(covers.len(), 17);
        assert!(covers.iter().all(|cover| (0.0..0.05).contains(cover)));
        let light: f32 = covers.iter().map(|cover| 1.0 - cover).product();
        assert!((1.0 - light - 0.25).abs() < 0.001);
    }
}
