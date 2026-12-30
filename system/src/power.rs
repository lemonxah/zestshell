use crate::command;
use zestshell_settings_protocol::{Choice, Field, Group, Page};

const TOOL: &str = "powerprofilesctl";

fn names(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.trim_start_matches(['*', ' ']).strip_suffix(':'))
        .filter(|name| !name.contains(' '))
        .collect()
}

fn label(name: &str) -> &str {
    match name {
        "performance" => "Performance",
        "balanced" => "Balanced",
        "power-saver" => "Power saver",
        other => other,
    }
}

pub fn page() -> Option<Page> {
    let active = command(TOOL, &["get"]).ok()?;
    let list = command(TOOL, &["list"]).ok()?;
    let options = names(&list)
        .into_iter()
        .rev()
        .map(|name| Choice::new(name, label(name)))
        .collect();
    let field = Field::choice(
        "power.profile",
        "Profile",
        active.trim(),
        "balanced",
        options,
    );
    Some(Page::new("Light and power", vec![Group::new("Power", vec![field])]).last())
}

pub fn set(name: &str, text: &str) -> Result<(), String> {
    if name != "profile" {
        return Ok(());
    }
    command(TOOL, &["set", text]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profiles_are_read() {
        let text = "* performance:\n    CpuDriver:\tamd_pstate\n    Degraded:   no\n\n  balanced:\n    CpuDriver:\tamd_pstate\n\n  power-saver:\n";
        assert_eq!(names(text), ["performance", "balanced", "power-saver"]);
    }
}
