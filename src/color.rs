//! Small RGB helpers: hex parsing/formatting, mixing, WCAG luminance and
//! contrast, and HLS conversion compatible with Python's `colorsys`
//! (which theme-sync.sh uses for the foreground derivation).

/// Python-style `round()` (round-half-even). Rust's `f64::round` rounds
/// half away from zero, which differs exactly on `.5` values
/// (e.g. 202.5 -> 202 in Python, 203 in Rust). theme-sync.sh mixes colors
/// in Python, so this must match or derived colors drift by 1 LSB.
pub fn round_half_even(x: f64) -> i64 {
    let f = x.floor();
    let d = x - f;
    if d < 0.5 {
        f as i64
    } else if d > 0.5 {
        f as i64 + 1
    } else if (f as i64) % 2 == 0 {
        f as i64
    } else {
        f as i64 + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }

    pub fn from_hex(s: &str) -> Option<Rgb> {
        let h = s.strip_prefix('#').unwrap_or(s);
        if h.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&h[0..2], 16).ok()?;
        let g = u8::from_str_radix(&h[2..4], 16).ok()?;
        let b = u8::from_str_radix(&h[4..6], 16).ok()?;
        Some(Rgb { r, g, b })
    }

    /// Lowercase `#rrggbb`, matching theme-sync.sh and the generated
    /// `.colors` files.
    pub fn to_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// `#aarrggbb` with full opacity, as used by the `[WM]` section.
    pub fn to_argb_hex(&self) -> String {
        format!("#ff{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn to_csv(&self) -> String {
        format!("{},{},{}", self.r, self.g, self.b)
    }

    /// Per-channel `round(c1 * (1 - t) + c2 * t)`, Python `mix()` semantics.
    pub fn mix(self, other: Rgb, t: f64) -> Rgb {
        let ch = |a: u8, b: u8| -> u8 {
            round_half_even(a as f64 * (1.0 - t) + b as f64 * t).clamp(0, 255) as u8
        };
        Rgb::new(ch(self.r, other.r), ch(self.g, other.g), ch(self.b, other.b))
    }

    /// Relative luminance (WCAG, sRGB linearization).
    pub fn luminance(&self) -> f64 {
        let lin = |c: u8| -> f64 {
            let c = c as f64 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// WCAG contrast ratio between two colors.
    pub fn contrast_ratio(&self, other: Rgb) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// `colorsys.rgb_to_hls`: returns (hue in [0, 1), lightness, saturation).
    pub fn to_hls(&self) -> (f64, f64, f64) {
        let r = self.r as f64 / 255.0;
        let g = self.g as f64 / 255.0;
        let b = self.b as f64 / 255.0;
        let maxc = r.max(g).max(b);
        let minc = r.min(g).min(b);
        let l = (minc + maxc) / 2.0;
        if minc == maxc {
            return (0.0, l, 0.0);
        }
        let s = if l <= 0.5 {
            (maxc - minc) / (maxc + minc)
        } else {
            (maxc - minc) / (2.0 - maxc - minc)
        };
        let rc = (maxc - r) / (maxc - minc);
        let gc = (maxc - g) / (maxc - minc);
        let bc = (maxc - b) / (maxc - minc);
        let h = if r == maxc {
            bc - gc
        } else if g == maxc {
            2.0 + rc - bc
        } else {
            4.0 + gc - rc
        };
        let mut h = (h / 6.0) % 1.0;
        if h < 0.0 {
            h += 1.0;
        }
        (h, l, s)
    }

    /// `colorsys.hls_to_rgb` with `h` in [0, 1).
    pub fn from_hls(h: f64, l: f64, s: f64) -> Rgb {
        fn v(m1: f64, m2: f64, hue: f64) -> f64 {
            let mut hue = hue % 1.0;
            if hue < 0.0 {
                hue += 1.0;
            }
            if hue < 1.0 / 6.0 {
                m1 + (m2 - m1) * hue * 6.0
            } else if hue < 0.5 {
                m2
            } else if hue < 2.0 / 3.0 {
                m1 + (m2 - m1) * (2.0 / 3.0 - hue) * 6.0
            } else {
                m1
            }
        }
        if s == 0.0 {
            let c = round_half_even(l * 255.0).clamp(0, 255) as u8;
            return Rgb::new(c, c, c);
        }
        let m2 = if l <= 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let m1 = 2.0 * l - m2;
        let ch = |hue: f64| -> u8 {
            round_half_even(v(m1, m2, hue) * 255.0).clamp(0, 255) as u8
        };
        Rgb::new(ch(h + 1.0 / 3.0), ch(h), ch(h - 1.0 / 3.0))
    }

    /// Boost a muted color toward a vivid target saturation, keeping hue
    /// and lightness. wallust/hellwal dark palettes come out muted — the
    /// mid-tone accents land around 6-15% saturation, which reads as a
    /// gray fog over the theme, while the wallpaper itself is ~32%.
    /// Colors below `SAT_FLOOR` are true grays (no real hue) and are
    /// left alone; colors already at/above `SAT_TARGET` are left alone.
    pub fn boost_saturation(self) -> Rgb {
        const SAT_FLOOR: f64 = 0.05;
        const SAT_TARGET: f64 = 0.35;
        const SAT_PULL: f64 = 0.7;
        let (h, l, sat) = self.to_hls();
        if sat < SAT_FLOOR || sat >= SAT_TARGET {
            return self;
        }
        let ns = sat + (SAT_TARGET - sat) * SAT_PULL;
        Rgb::from_hls(h, l, ns.clamp(0.0, 1.0))
    }
}
