//! Palette extraction (via external backends, see [`crate::backends`])
//! and the theme derivation that theme-sync.sh performs (day/night
//! formulas + contrast guard).
//!
//! The derivation mirrors theme-sync.sh line by line so the colors here
//! are the same ones the rest of the theme already uses.

use crate::color::{round_half_even, Rgb};
use anyhow::{Context, Result};
use image::GenericImageView;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Palette {
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    pub colors: [Rgb; 16],
}

impl Palette {
    /// Boost the saturation of a dynamically extracted palette (wallust /
    /// hellwal). Static (hand-drawn) palettes are NOT boosted: the user
    /// chose those colors deliberately. Called from `backends::load_palette`.
    pub fn boost_saturation(&mut self, cfg: &crate::config::SaturationConfig) {
        self.background = self.background.boost_saturation(cfg);
        self.foreground = self.foreground.boost_saturation(cfg);
        self.cursor = self.cursor.boost_saturation(cfg);
        for i in 0..16 {
            self.colors[i] = self.colors[i].boost_saturation(cfg);
        }
    }

    /// Per-engine fine tuning (`[tune.<engine>]`): every color of the
    /// palette through the same HLS transform, so the palette and the
    /// theme colors derived from it shift together. An identity tune is
    /// a no-op (see `Rgb::tune`).
    pub fn tune(&mut self, tune: &crate::config::Tune) {
        if tune.is_identity() {
            return;
        }
        self.background = self.background.tune(tune);
        self.foreground = self.foreground.tune(tune);
        self.cursor = self.cursor.tune(tune);
        for i in 0..16 {
            self.colors[i] = self.colors[i].tune(tune);
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThemeColors {
    pub bg: Rgb,
    pub fg: Rgb,
    pub accent: Rgb,
    pub muted: Rgb,
}

impl ThemeColors {
    /// Per-engine fine tuning (`[tune.<engine>]`): the four theme colors
    /// through the same HLS transform as the palette. MD3 needs this —
    /// its theme colors come straight from the scheme, not from the
    /// palette, so tuning the palette alone would leave them behind.
    pub fn tune(&mut self, tune: &crate::config::Tune) {
        if tune.is_identity() {
            return;
        }
        self.bg = self.bg.tune(tune);
        self.fg = self.fg.tune(tune);
        self.accent = self.accent.tune(tune);
        self.muted = self.muted.tune(tune);
    }
}

/// Mean color of the image (theme-sync.sh's AVGHEX): the same computation
/// wallust's `resized` backend does — decode, halve each dimension once
/// when either side is >= 1024, Gaussian-resize, then average the RGB
/// bytes. Uses the `image` crate directly (no wallust library).
pub fn average_color(image: &Path) -> Result<Rgb> {
    let img = image::ImageReader::open(image)
        .context("cannot open wallpaper")?
        .with_guessed_format()
        .context("cannot guess wallpaper format")?
        .decode()
        .context("cannot decode wallpaper")?;
    let (true_w, true_h) = img.dimensions();
    let (w, h) = if true_w >= 1024 || true_h >= 1024 {
        (true_w / 2, true_h / 2)
    } else {
        (true_w, true_h)
    };
    let bytes = img
        .resize(w, h, image::imageops::FilterType::Gaussian)
        .into_rgb8()
        .into_raw();
    let mut r: u64 = 0;
    let mut g: u64 = 0;
    let mut b: u64 = 0;
    let mut n: u64 = 0;
    for px in bytes.chunks_exact(3) {
        r += px[0] as u64;
        g += px[1] as u64;
        b += px[2] as u64;
        n += 1;
    }
    anyhow::ensure!(n > 0, "wallpaper has no pixels");
    Ok(Rgb::new((r / n) as u8, (g / n) as u8, (b / n) as u8))
}

/// Four theme colors straight from the image: split it into a 2x2 grid
/// (top-left, top-right, bottom-left, bottom-right) and take the mean
/// color of each quadrant. Pure arithmetic on pixel coordinates — the
/// image is never cut into separate files. No palette engine involved,
/// so the four colors do not depend on wallust/hellwal at all.
pub fn quadrant_colors(image: &Path) -> Result<[Rgb; 4]> {
    let img = image::ImageReader::open(image)
        .context("cannot open wallpaper")?
        .with_guessed_format()
        .context("cannot guess wallpaper format")?
        .decode()
        .context("cannot decode wallpaper")?;
    let (true_w, true_h) = img.dimensions();
    let (w, h) = if true_w >= 1024 || true_h >= 1024 {
        (true_w / 2, true_h / 2)
    } else {
        (true_w, true_h)
    };
    let rgb = img
        .resize(w, h, image::imageops::FilterType::Gaussian)
        .into_rgb8();
    let mut out = [Rgb::new(0, 0, 0); 4];
    // Quadrant bounds: [x0, y0, x1, y1] in the resized image.
    let hw = w / 2;
    let hh = h / 2;
    let bounds = [
        (0, 0, hw, hh),     // top-left
        (hw, 0, w, hh),     // top-right
        (0, hh, hw, h),     // bottom-left
        (hw, hh, w, h),     // bottom-right
    ];
    for (i, (x0, y0, x1, y1)) in bounds.iter().enumerate() {
        let mut r: u64 = 0;
        let mut g: u64 = 0;
        let mut b: u64 = 0;
        let mut n: u64 = 0;
        for y in *y0..*y1 {
            for x in *x0..*x1 {
                let px = rgb.get_pixel(x, y);
                r += px[0] as u64;
                g += px[1] as u64;
                b += px[2] as u64;
                n += 1;
            }
        }
        anyhow::ensure!(n > 0, "quadrant {i} has no pixels");
        out[i] = Rgb::new((r / n) as u8, (g / n) as u8, (b / n) as u8);
    }
    Ok(out)
}

/// Day branch: light background from the image mean (85% white), foreground
/// from the same hue at lightness 0.15, accent = color5, muted = 50% mix
/// of accent and background, then the contrast guard.
pub fn derive_day(p: &Palette, avg: Rgb, cfg: &crate::config::SaturationConfig) -> ThemeColors {
    let ch = |c: u8| -> u8 {
        round_half_even(c as f64 * 0.15 + 255.0 * 0.85).clamp(0, 255) as u8
    };
    let bg = Rgb::new(ch(avg.r), ch(avg.g), ch(avg.b));
    let (h, _l, s) = avg.to_hls();
    let fg = Rgb::from_hls(h, 0.15, s.min(0.5));
    let accent = p.colors[5];
    let muted = accent.mix(bg, 0.5);
    let (accent, muted) = contrast_guard(bg, fg, accent, muted, false);
    // The guard mixes toward fg/bg for contrast, which washes the
    // vividness out; restore it (lightness preserved, so the contrast
    // the guard ensured stays roughly the same).
    let accent = accent.boost_saturation(cfg);
    let muted = muted.boost_saturation(cfg);
    ThemeColors {
        bg,
        fg,
        accent,
        muted,
    }
}

/// Pick the most saturated color at a fixed index across the four
/// quadrant palettes (the same index the single-palette derivation uses,
/// just four candidates instead of one).
fn most_saturated_at(pals: &[Palette; 4], idx: usize) -> Rgb {
    let mut best = pals[0].colors[idx];
    let mut best_s = best.to_hls().2;
    for p in &pals[1..] {
        let c = p.colors[idx];
        let (_, _, s) = c.to_hls();
        if s > best_s {
            best = c;
            best_s = s;
        }
    }
    best
}

/// Night branch from four quadrant palettes: same rules as
/// [`derive_night`], but each role picks the best candidate across the
/// four palettes — bg is the darkest background, fg the foreground with
/// the best contrast to it, accent the most saturated color4, muted the
/// most saturated color8. The whole-wallpaper palette is still the
/// source of the 16 colors; only bg/fg/accent/muted come from quadrants.
pub fn derive_night_from_quadrants(
    pals: &[Palette; 4],
    cfg: &crate::config::SaturationConfig,
) -> ThemeColors {
    let mut bg = pals
        .iter()
        .map(|p| p.background)
        .min_by(|a, b| a.luminance().partial_cmp(&b.luminance()).unwrap())
        .unwrap();
    let mut fg = pals
        .iter()
        .map(|p| p.foreground)
        .max_by(|a, b| {
            bg.contrast_ratio(*a)
                .partial_cmp(&bg.contrast_ratio(*b))
                .unwrap()
        })
        .unwrap();
    if bg.luminance() > 0.22 {
        bg = bg.mix(Rgb::from_hex("#101216").unwrap(), 0.78);
    }
    if bg.contrast_ratio(fg) < 4.5 {
        fg = if bg.luminance() < 0.4 {
            Rgb::from_hex("#f5f5f5").unwrap()
        } else {
            Rgb::from_hex("#1a1a1a").unwrap()
        };
    }
    let accent = most_saturated_at(pals, 4);
    let muted = most_saturated_at(pals, 8);
    let (accent, muted) = contrast_guard(bg, fg, accent, muted, true);
    let accent = accent.boost_saturation(cfg);
    let muted = muted.boost_saturation(cfg);
    ThemeColors {
        bg,
        fg,
        accent,
        muted,
    }
}

/// Day branch from four quadrant palettes: bg/fg still come from the
/// image mean (same as [`derive_day`]); accent is the most saturated
/// color5 across the four palettes, muted is accent mixed halfway to bg.
pub fn derive_day_from_quadrants(
    pals: &[Palette; 4],
    avg: Rgb,
    cfg: &crate::config::SaturationConfig,
) -> ThemeColors {
    let ch = |c: u8| -> u8 {
        round_half_even(c as f64 * 0.15 + 255.0 * 0.85).clamp(0, 255) as u8
    };
    let bg = Rgb::new(ch(avg.r), ch(avg.g), ch(avg.b));
    let (h, _l, s) = avg.to_hls();
    let fg = Rgb::from_hls(h, 0.15, s.min(0.5));
    let accent = most_saturated_at(pals, 5);
    let muted = accent.mix(bg, 0.5);
    let (accent, muted) = contrast_guard(bg, fg, accent, muted, false);
    let accent = accent.boost_saturation(cfg);
    let muted = muted.boost_saturation(cfg);
    ThemeColors {
        bg,
        fg,
        accent,
        muted,
    }
}

/// Night branch: darken the palette background if too bright, ensure the
/// foreground has 4.5:1 contrast, accent = color4, muted = color8, then
/// the contrast guard.
pub fn derive_night(p: &Palette, cfg: &crate::config::SaturationConfig) -> ThemeColors {
    let mut bg = p.background;
    let mut fg = p.foreground;
    if bg.luminance() > 0.22 {
        bg = bg.mix(Rgb::from_hex("#101216").unwrap(), 0.78);
    }
    if bg.contrast_ratio(fg) < 4.5 {
        fg = if bg.luminance() < 0.4 {
            Rgb::from_hex("#f5f5f5").unwrap()
        } else {
            Rgb::from_hex("#1a1a1a").unwrap()
        };
    }
    let accent = p.colors[4];
    let muted = p.colors[8];
    let (accent, muted) = contrast_guard(bg, fg, accent, muted, true);
    // The guard mixes toward fg/bg for contrast, which washes the
    // vividness out; restore it (lightness preserved, so the contrast
    // the guard ensured stays roughly the same).
    let accent = accent.boost_saturation(cfg);
    let muted = muted.boost_saturation(cfg);
    ThemeColors {
        bg,
        fg,
        accent,
        muted,
    }
}

/// Contrast guard (theme-sync.sh): accent/muted must stand out from both
/// the background and the foreground; nudge them toward the other side
/// when they don't. Six rounds, same thresholds.
fn contrast_guard(bg: Rgb, fg: Rgb, mut acc: Rgb, mut mut_: Rgb, night: bool) -> (Rgb, Rgb) {
    for _ in 0..6 {
        if bg.contrast_ratio(acc) < 1.8 {
            acc = acc.mix(fg, 0.3);
        }
        if bg.contrast_ratio(mut_) < 1.5 {
            mut_ = mut_.mix(fg, 0.3);
        }
        if !night {
            if fg.contrast_ratio(acc) < 1.8 {
                acc = acc.mix(bg, 0.3);
            }
            if fg.contrast_ratio(mut_) < 1.8 {
                mut_ = mut_.mix(bg, 0.3);
            }
        }
    }
    (acc, mut_)
}
