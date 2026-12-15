// SPDX-License-Identifier: MIT

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgb([f64; 3]);

impl Rgb {
    pub(crate) const BLACK: Self = Self([0.0; 3]);
    pub(crate) const WHITE: Self = Self([1.0; 3]);

    /// `#rgb`, `#rrggbb` or `#rrggbbaa`; anything else is a neutral gray.
    pub(crate) fn parse(hex: &str) -> Self {
        let digits: Vec<f64> = hex
            .trim_start_matches('#')
            .chars()
            .filter_map(|digit| digit.to_digit(16).map(f64::from))
            .collect();
        match digits.as_slice() {
            [r, g, b] => Self([r / 15.0, g / 15.0, b / 15.0]),
            [r1, r2, g1, g2, b1, b2, ..] => {
                Self([(r1, r2), (g1, g2), (b1, b2)].map(|(high, low)| (high * 16.0 + low) / 255.0))
            }
            _ => Self([0.55; 3]),
        }
    }

    pub(crate) fn hex(self) -> String {
        let [r, g, b] = self
            .0
            .map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    pub(crate) fn mix(self, other: Self, amount: f64) -> Self {
        let mut mixed = self.0;
        for (part, target) in mixed.iter_mut().zip(other.0) {
            *part += (target - *part) * amount;
        }
        Self(mixed)
    }

    /// Hue in turns, then saturation and lightness from 0 to 1.
    pub(crate) fn to_hsl(self) -> (f64, f64, f64) {
        let [r, g, b] = self.0;
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (lightness, spread) = ((max + min) / 2.0, max - min);
        if spread < 1e-6 {
            return (0.0, 0.0, lightness);
        }
        let saturation = spread / (1.0 - (2.0 * lightness - 1.0).abs()).max(1e-6);
        let sextant = if max == r {
            (g - b) / spread
        } else if max == g {
            (b - r) / spread + 2.0
        } else {
            (r - g) / spread + 4.0
        };
        ((sextant / 6.0).rem_euclid(1.0), saturation, lightness)
    }

    pub(crate) fn from_hsl(hue: f64, saturation: f64, lightness: f64) -> Self {
        let reach = saturation * lightness.min(1.0 - lightness);
        Self([0.0, 8.0, 4.0].map(|offset: f64| {
            let k = (offset + hue.rem_euclid(1.0) * 12.0) % 12.0;
            lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        }))
    }
}
