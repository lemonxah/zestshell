use crate::process;

pub const USUAL: &str = "Adwaita Sans,Inter,sans-serif";

fn escaped(names: &str) -> String {
    let mut pattern = String::with_capacity(names.len());
    for letter in names.chars() {
        if matches!(letter, '\\' | '-' | ':') {
            pattern.push('\\');
        }
        pattern.push(letter);
    }
    pattern
}

pub fn family(names: &str) -> Option<String> {
    let words = ["-f", "%{family[0]}", "--", &escaped(names)];
    process::output("fc-match", &words)
        .ok()
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_escaped_for_fontconfig() {
        assert_eq!(escaped("A-B: C,sans-serif"), "A\\-B\\: C,sans\\-serif");
        assert_eq!(escaped("Fira Code"), "Fira Code");
    }
}
