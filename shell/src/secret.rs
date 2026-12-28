use std::fmt;
use zeroize::Zeroizing;

const ROOM: usize = 512;
const LONGEST: usize = 500;

#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Default for Secret {
    fn default() -> Self {
        Self(Zeroizing::new(String::with_capacity(ROOM)))
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret")
    }
}

impl Secret {
    pub fn text(&self) -> &str {
        &self.0
    }

    pub fn letters(&self) -> usize {
        self.0.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn add(&mut self, text: &str) {
        for letter in text.chars().filter(|letter| !letter.is_control()) {
            if self.0.len() + letter.len_utf8() > LONGEST {
                return;
            }
            self.0.push(letter);
        }
    }

    pub fn remove_last(&mut self) {
        self.0.pop();
    }

    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_stays_in_its_place_and_out_of_messages() {
        let mut secret = Secret::default();
        let place = secret.0.as_ptr();
        secret.add("orange\n\u{1b}é");
        assert_eq!(secret.text(), "orangeé");
        assert_eq!(secret.letters(), 7);
        secret.remove_last();
        assert_eq!(secret.text(), "orange");
        secret.add(&"é".repeat(400));
        assert_eq!(secret.text().len(), LONGEST);
        assert_eq!(secret.0.as_ptr(), place);
        assert_eq!(format!("{secret:?}"), "Secret");
        assert_eq!(secret.take().text().len(), LONGEST);
        assert!(secret.is_empty());
    }
}
