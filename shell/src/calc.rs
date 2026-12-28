struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    depth: usize,
}

const DEEPEST: usize = 64;

impl Reader<'_> {
    fn next(&mut self) -> Option<u8> {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn eat(&mut self, sign: u8) -> bool {
        let found = self.next() == Some(sign);
        self.at += usize::from(found);
        found
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.eat(b'+') {
                value += self.product()?;
            } else if self.eat(b'-') {
                value -= self.product()?;
            } else {
                return Some(value);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        loop {
            if self.eat(b'*') {
                value *= self.signed()?;
            } else if self.eat(b'/') {
                value /= self.signed()?;
            } else if self.eat(b'%') {
                if self
                    .next()
                    .is_some_and(|sign| sign.is_ascii_digit() || sign == b'(')
                {
                    value %= self.signed()?;
                } else {
                    value /= 100.0;
                }
            } else {
                return Some(value);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let value = if self.eat(b'-') {
            -self.signed()?
        } else {
            let base = self.single()?;
            if self.eat(b'^') {
                base.powf(self.signed()?)
            } else {
                base
            }
        };
        self.depth -= 1;
        Some(value)
    }

    fn single(&mut self) -> Option<f64> {
        if self.eat(b'(') {
            let value = self.sum()?;
            return self.eat(b')').then_some(value);
        }
        let first = self.next()?;
        let start = self.at;
        if first.is_ascii_digit() || first == b'.' {
            while self
                .text
                .get(self.at)
                .is_some_and(|sign| sign.is_ascii_digit() || *sign == b'.')
            {
                self.at += 1;
            }
            return std::str::from_utf8(&self.text[start..self.at])
                .ok()?
                .parse()
                .ok();
        }
        while self.text.get(self.at).is_some_and(u8::is_ascii_alphabetic) {
            self.at += 1;
        }
        let name = std::str::from_utf8(&self.text[start..self.at]).ok()?;
        match name {
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            _ => {}
        }
        if !self.eat(b'(') {
            return None;
        }
        let value = self.sum()?;
        if !self.eat(b')') {
            return None;
        }
        Some(match name {
            "sqrt" => value.sqrt(),
            "sin" => value.sin(),
            "cos" => value.cos(),
            "tan" => value.tan(),
            "ln" => value.ln(),
            "log" => value.log10(),
            "abs" => value.abs(),
            "round" => value.round(),
            "floor" => value.floor(),
            "ceil" => value.ceil(),
            _ => return None,
        })
    }
}

pub fn result(text: &str) -> Option<String> {
    let text = text.trim();
    let is_sum = text.bytes().any(|sign| b"+-*/%^(".contains(&sign))
        && text
            .bytes()
            .any(|sign| sign.is_ascii_digit() || sign == b'(');
    if !is_sum {
        return None;
    }
    let text = text.replace(',', ".").to_lowercase();
    let mut reader = Reader {
        text: text.as_bytes(),
        at: 0,
        depth: 0,
    };
    let value = reader.sum()?;
    if reader.next().is_some() || !value.is_finite() {
        return None;
    }
    let text = format!("{value:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    Some(if text == "-0" { "0" } else { text }.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_calculated() {
        for (text, wanted) in [
            ("1+2*3", "7"),
            ("(1+2)*3", "9"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("10 % 4", "2"),
            ("50%*80", "40"),
            ("200*15%", "30"),
            ("0.1+0.2", "0.3"),
            ("1,5*2", "3"),
            ("sqrt(16)+pi*0", "4"),
            ("7/2", "3.5"),
        ] {
            assert_eq!(result(text).as_deref(), Some(wanted), "{text}");
        }
    }

    #[test]
    fn words_and_unfinished_sums_give_nothing() {
        let deep = "(".repeat(500);
        for text in [
            "", "5", "firefox", "1+", "a-b", "1/0", "2 3+1", "e-mail", &deep,
        ] {
            assert_eq!(result(text), None, "{text}");
        }
    }
}
