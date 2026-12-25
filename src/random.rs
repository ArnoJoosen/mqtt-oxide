//! Random input for tests: anything can arrive from a broker, and none of it may crash the app.
//! The same seed always gives the same input, so a failure can be repeated.
//!
//! `RANDOM_ROUNDS=50 cargo test random` tries 50 times as much.

/// The seeds to try. `usual` is how many a normal run takes.
pub fn seeds(usual: u64) -> std::ops::RangeInclusive<u64> {
    let times = std::env::var("RANDOM_ROUNDS").map_or(1, |times| times.parse().unwrap());
    1..=usual * times
}

pub struct Random {
    seed: u64,
    state: u64,
}

impl Drop for Random {
    #[expect(clippy::print_stderr, reason = "tells how to repeat a failed test")]
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("The random input had seed {}.", self.seed);
        }
    }
}

impl Random {
    pub fn new(seed: u64) -> Self {
        // Spreads the bits, because seeds are small numbers that differ little.
        let state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        Self { seed, state }
    }

    /// A number from 0 up to but not including `limit`.
    pub fn below(&mut self, limit: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        // The high bits are the most random ones.
        usize::try_from((self.state >> 16) % limit as u64).unwrap()
    }

    pub fn byte(&mut self) -> u8 {
        u8::try_from(self.below(256)).unwrap()
    }

    pub fn pick<'a, T: ?Sized>(&mut self, choices: &[&'a T]) -> &'a T {
        choices[self.below(choices.len())]
    }

    pub fn bytes(&mut self, limit: usize) -> Vec<u8> {
        (0..self.below(limit)).map(|_| self.byte()).collect()
    }

    /// Damages a few places: changes, removes, repeats or adds bytes.
    pub fn damage(&mut self, bytes: &mut Vec<u8>) {
        for _ in 0..=self.below(3) {
            let at = self.below(bytes.len() + 1);
            let end = (at + self.below(8)).min(bytes.len());
            match self.below(4) {
                0 if at < bytes.len() => bytes[at] = self.byte(),
                1 => drop(bytes.drain(at..end)),
                2 => bytes.extend_from_within(at..end),
                _ => bytes.insert(at, self.byte()),
            }
        }
    }

    /// Text with characters that are easy to handle wrongly.
    pub fn text(&mut self, limit: usize) -> String {
        let parts = [
            "a",
            "Z",
            "0",
            " ",
            "/",
            "~",
            "~1",
            ".",
            "\"",
            "\\",
            "\n",
            "\t",
            "\u{7f}",
            "é",
            "e\u{301}",
            "漢",
            "🦀",
            "👩‍👩‍👧",
            "\u{202e}",
            "\u{feff}",
            "\u{200b}",
            "ﷺ",
            "$SYS",
        ];
        (0..self.below(limit)).map(|_| self.pick(&parts)).collect()
    }

    /// JSON as the app may get it.
    pub fn json(&mut self, depth: usize) -> String {
        match self.below(if depth == 0 { 5 } else { 8 }) {
            0 => serde_json::to_string(&self.text(8)).unwrap(),
            1 => self
                .pick(&[
                    "0",
                    "-0",
                    "-0.0",
                    "1e999",
                    "1E-999",
                    "21.50",
                    "123456789012345678901234567890",
                ])
                .into(),
            2 => self.below(1000).to_string(),
            3 => self.pick(&["true", "false", "null"]).into(),
            4 => self.pick(&["{}", "[]", "[[]]", "{\"\":{}}"]).into(),
            5 => {
                let items: Vec<_> = (0..self.below(5)).map(|_| self.json(depth - 1)).collect();
                format!("[{}]", items.join(","))
            }
            _ => {
                let fields = (0..self.below(5)).map(|_| {
                    let name = serde_json::to_string(&self.text(4)).unwrap();
                    format!("{name}: {}", self.json(depth - 1))
                });
                format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
            }
        }
    }

    /// The content of a message: good, damaged or complete nonsense.
    pub fn payload(&mut self) -> Vec<u8> {
        match self.below(6) {
            0 => self.bytes(200),
            1 => self.text(60).into(),
            // Deeper than the JSON library accepts.
            2 => self
                .pick(&["[", "{\"a\":", "[{\"\":"])
                .repeat(self.below(300))
                .into(),
            3 => {
                let mut json = self.json(4).into_bytes();
                self.damage(&mut json);
                json
            }
            _ => self.json(4).into(),
        }
    }
}
