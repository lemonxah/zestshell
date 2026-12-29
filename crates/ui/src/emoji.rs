use std::ops::RangeInclusive;

const JOINER: char = '\u{200d}';
const IN_COLOUR: char = '\u{fe0f}';
const AS_TEXT: char = '\u{fe0e}';

const COLOURED: [RangeInclusive<char>; 41] = [
    '\u{231a}'..='\u{231b}',
    '\u{23e9}'..='\u{23ec}',
    '\u{23f0}'..='\u{23f0}',
    '\u{23f3}'..='\u{23f3}',
    '\u{25fd}'..='\u{25fe}',
    '\u{2614}'..='\u{2615}',
    '\u{2648}'..='\u{2653}',
    '\u{267f}'..='\u{267f}',
    '\u{2693}'..='\u{2693}',
    '\u{26a1}'..='\u{26a1}',
    '\u{26aa}'..='\u{26ab}',
    '\u{26bd}'..='\u{26be}',
    '\u{26c4}'..='\u{26c5}',
    '\u{26ce}'..='\u{26ce}',
    '\u{26d4}'..='\u{26d4}',
    '\u{26ea}'..='\u{26ea}',
    '\u{26f2}'..='\u{26f3}',
    '\u{26f5}'..='\u{26f5}',
    '\u{26fa}'..='\u{26fa}',
    '\u{26fd}'..='\u{26fd}',
    '\u{2705}'..='\u{2705}',
    '\u{270a}'..='\u{270b}',
    '\u{2728}'..='\u{2728}',
    '\u{274c}'..='\u{274c}',
    '\u{274e}'..='\u{274e}',
    '\u{2753}'..='\u{2755}',
    '\u{2757}'..='\u{2757}',
    '\u{2795}'..='\u{2797}',
    '\u{27b0}'..='\u{27b0}',
    '\u{27bf}'..='\u{27bf}',
    '\u{2b1b}'..='\u{2b1c}',
    '\u{2b50}'..='\u{2b50}',
    '\u{2b55}'..='\u{2b55}',
    '\u{1f004}'..='\u{1f004}',
    '\u{1f0cf}'..='\u{1f0cf}',
    '\u{1f18e}'..='\u{1f18e}',
    '\u{1f191}'..='\u{1f19a}',
    '\u{1f1e6}'..='\u{1f1ff}',
    '\u{1f201}'..='\u{1f251}',
    '\u{1f300}'..='\u{1f64f}',
    '\u{1f680}'..='\u{1faff}',
];

fn is_coloured(letter: char) -> bool {
    letter >= '\u{231a}' && COLOURED.iter().any(|range| range.contains(&letter))
}

fn continues(letter: char) -> bool {
    matches!(
        letter,
        JOINER | IN_COLOUR | '\u{20e3}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}'
    )
}

pub fn parts(text: &str) -> Vec<(&str, bool)> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut was_emoji = false;
    let mut before = None;
    let mut letters = text.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let next = letters.peek().map(|(_, next)| *next);
        let is_emoji = next == Some(IN_COLOUR)
            || is_coloured(letter) && next != Some(AS_TEXT)
            || was_emoji && (continues(letter) || before == Some(JOINER));
        if is_emoji != was_emoji {
            if at > start {
                parts.push((&text[start..at], was_emoji));
            }
            (start, was_emoji) = (at, is_emoji);
        }
        before = Some(letter);
    }
    if start < text.len() {
        parts.push((&text[start..], was_emoji));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_are_parted_from_text() {
        assert_eq!(parts("plain 123"), [("plain 123", false)]);
        assert_eq!(
            parts("I ❤️ 🍕!"),
            [
                ("I ", false),
                ("❤️", true),
                (" ", false),
                ("🍕", true),
                ("!", false)
            ]
        );
        for whole in ["👩‍❤️‍👨", "👍🏽", "1️⃣", "🇿🇦", "🏴󠁧󠁢󠁳󠁣󠁴󠁿", "🧑‍🚀🎉"]
        {
            assert_eq!(parts(whole), [(whole, true)], "{whole}");
        }
        assert_eq!(parts("❤ ☺︎ ⚡︎"), [("❤ ☺︎ ⚡︎", false)]);
        assert!(parts("").is_empty());
    }
}
