use super::{BODY, View, quiet, sheet};
use crate::message::Message;
use crate::services::Order;
use crate::services::tray::{Check, Entry, Order as Tray};
use crate::state::State;
use zestshell_common::tr;
use zestshell_ui::{Icon, Length, Role, column, icon, picture, row, scroll, space, text};

const WIDTH: f32 = 260.0;
const ROW: f32 = 32.0;

fn at<'a>(entries: &'a [Entry], path: &[usize]) -> &'a [Entry] {
    match path.split_first() {
        None => entries,
        Some((first, rest)) => match entries.get(*first) {
            Some(Entry::Item { children, .. }) => at(children, rest),
            _ => entries,
        },
    }
}

pub fn menu(state: &State) -> View {
    let look = &state.look;
    let Some(menu) = &state.menu else {
        return sheet(look, row([quiet(tr!("Loading"), look)]).pad(10.0, 14.0)).radius(14.0);
    };
    let path = &state.menu_path;
    let mut rows = Vec::new();
    let line = |parts: Vec<View>| {
        row(parts)
            .gap(9.0)
            .pad(0.0, 10.0)
            .height(Length::Px(ROW))
            .width(Length::Px(WIDTH))
            .radius(9.0)
    };
    if let Some((_, before)) = path.split_last() {
        rows.push(
            line(vec![
                icon(Icon::ChevronLeft, 14.0, look.muted),
                text(tr!("Back"), BODY, look.muted).wide(),
            ])
            .hover(look.raised)
            .on(Message::SubMenu(before.to_vec()))
            .role(Role::MenuItem),
        );
    }
    for (place, entry) in at(&menu.entries, path).iter().enumerate() {
        let Entry::Item {
            id,
            label,
            is_enabled,
            check,
            icon: sign,
            children,
        } = entry
        else {
            rows.push(
                row([space()
                    .width(Length::Px(WIDTH))
                    .height(Length::Px(1.0))
                    .fill(look.line())])
                .pad(4.0, 0.0),
            );
            continue;
        };
        let ink = if *is_enabled {
            look.text
        } else {
            look.muted.fade(0.6)
        };
        let mut parts = Vec::new();
        match check {
            Some(Check::Box(true)) => parts.push(icon(Icon::Check, 14.0, look.accent)),
            Some(Check::Radio(true)) => parts.push(icon(Icon::CircleDot, 14.0, look.accent)),
            Some(_) => parts.push(space().width(Length::Px(14.0))),
            None => {}
        }
        if let Some(sign) = sign {
            parts.push(picture(sign.clone(), 16.0, 16.0).whole());
        }
        parts.push(text(label, BODY, ink).wide());
        if !children.is_empty() {
            parts.push(icon(Icon::ChevronRight, 14.0, look.muted));
        }
        let item = line(parts);
        let item = match check {
            Some(Check::Box(is_on)) => item.role(Role::MenuItemCheckBox).toggled(*is_on),
            Some(Check::Radio(is_on)) => item.role(Role::MenuItemRadio).toggled(*is_on),
            None => item.role(Role::MenuItem),
        };
        rows.push(if !is_enabled {
            item
        } else if children.is_empty() {
            item.hover(look.raised)
                .on(Message::Order(Order::Tray(Tray::Choose(
                    menu.address.clone(),
                    *id,
                ))))
        } else {
            let mut deeper = path.clone();
            deeper.push(place);
            item.hover(look.raised)
                .on(Message::SubMenu(deeper))
                .about(tr!("Opens a menu"))
        });
    }
    let rows = column(rows).gap(1.0).role(Role::Menu).name(tr!("Menu"));
    let inside = scroll("menu", rows).width(Length::Px(WIDTH));
    sheet(look, column([inside]).pad(7.0, 7.0)).radius(14.0)
}
