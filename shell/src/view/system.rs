use super::{BODY, View, gibibytes, heading, quiet};
use crate::state::State;
use crate::system::names;
use zestshell_common::tr;
use zestshell_ui::{Colour, Icon, Length, Role, column, icon, row, space, stack, text};

fn meter(state: &State, sign: Icon, name: &str, words: String, part: f32, ink: Colour) -> View {
    let look = &state.look;
    column([
        row([
            icon(sign, 15.0, look.muted),
            text(name, BODY, look.text).weight(600).wide(),
            quiet(words, look),
        ])
        .gap(8.0)
        .wide(),
        stack([
            space()
                .wide()
                .height(Length::Px(7.0))
                .radius(3.5)
                .fill(look.track()),
            space()
                .width(Length::Px(288.0 * part.clamp(0.02, 1.0)))
                .height(Length::Px(7.0))
                .radius(3.5)
                .fill(ink),
        ])
        .wide()
        .height(Length::Px(7.0)),
    ])
    .gap(6.0)
    .wide()
    .role(Role::Label)
}

pub fn system(state: &State) -> Vec<View> {
    let (look, system) = (&state.look, &state.system);
    let mut parts = vec![heading(tr!("System"), look)];
    parts.push(meter(
        state,
        Icon::Cpu,
        tr!("Processor"),
        format!("{:.0}%", system.cpu * 100.0),
        system.cpu,
        look.level(system.cpu, 0.75, 0.9),
    ));
    if let Some(degrees) = system.temperature {
        let part = degrees / 100.0;
        let hottest = state.config.system.hottest / 100.0;
        parts.push(meter(
            state,
            Icon::Thermometer,
            tr!("Temperature"),
            format!("{degrees:.0} °C"),
            part,
            look.level(part, hottest - 0.1, hottest),
        ));
    }
    let part = system.memory as f32 / system.memory_total.max(1) as f32;
    parts.push(meter(
        state,
        Icon::MemoryStick,
        tr!("Memory"),
        tr!(
            "{} of {} GiB",
            format!("{:.1}", gibibytes(system.memory)),
            format!("{:.1}", gibibytes(system.memory_total))
        ),
        part,
        look.level(part, 0.75, 0.85),
    ));
    for (disk, name) in system.disks.iter().zip(names(&system.disks)) {
        let part = disk.used();
        parts.push(meter(
            state,
            disk.icon(),
            &name,
            tr!(
                "{} of {} GiB free",
                gibibytes(disk.free).round(),
                gibibytes(disk.total).round()
            ),
            part,
            look.level(part, 0.8, 0.9),
        ));
    }
    parts
}
