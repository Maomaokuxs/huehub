//! Palette extraction (wallust library) and the theme derivation that
//! theme-sync.sh performs (day/night formulas + contrast guard).
//!
//! The derivation mirrors theme-sync.sh line by line so the colors here
//! are the same ones the rest of the theme already uses.

use crate::color::{round_half_even, Rgb};
use anyhow::{Context, Result};
use std::path::Path;
use wallust::colors::Myrgb;

#[derive(Debug, Clone)]
pub struct Palette {
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    pub colors: [Rgb; 16],
}

#[derive(Debug, Clone)]
pub struct ThemeColors {
    pub bg: Rgb,
    pub fg: Rgb,
    pub accent: Rgb,
    pub muted: Rgb,
}

fn myrgb(m: Myrgb) -> Rgb {
    let (r, g, b) = m.to_rgb8();
    Rgb::new(r, g, b)
}

/// Parse the `key #rrggbb` lines printed by `palette --raw`
/// (background/foreground/cursor/color0..color15, all 19 required).
pub fn parse_raw_palette(text: &str) -> Result<Palette> {
    let get = |key: &str| -> Result<Rgb> {
        text.lines()
            .find_map(|line| {
                let (k, v) = line.split_once(' ')?;
                if k == key {
                    Rgb::from_hex(v.trim())
                } else {
                    None
                }
            })
            .with_context(|| format!("palette output is missing {key}"))
    };
    let mut colors = [Rgb::new(0, 0, 0); 16];
    for (i, c) in colors.iter_mut().enumerate() {
        *c = get(&format!("color{i}"))?;
    }
    Ok(Palette {
        background: get("background")?,
        foreground: get("foreground")?,
        cursor: get("cursor")?,
        colors,
    })
}

fn load_config() -> Result<wallust::config::Config> {
    let globals = wallust::args::Globals::default();
    wallust::config::Config::new(&globals).context("failed to load wallust config")
}

/// Load the user's wallust.toml, force the day/night palette variant, and
/// generate the palette for `image` with the wallust library. The wallust
/// CLI is invoked with `-b resized -c salience -p light16|dark16 -k`; the
/// first three come from the toml / the palette override below, and
/// `check_contrast` comes from the toml, so this is the same call.
pub fn load_palette(image: &Path, light: bool) -> Result<Palette> {
    let mut conf = load_config()?;
    conf.palette = if light {
        wallust::palettes::Palette::Light16
    } else {
        wallust::palettes::Palette::Dark16
    };
    conf.true_th = conf.threshold.unwrap_or_default();
    let cache_path = dirs::cache_dir().context("no cache dir")?;
    // overwrite_cache = true, mirroring the CLI's `-w` flag that
    // theme-sync.sh always passes: always recompute instead of trusting a
    // possibly stale cached palette.
    let colors = wallust::gen_colors(image, &conf, false, &cache_path, false, true, true)
        .context("wallust palette generation failed")?;
    Ok(Palette {
        background: myrgb(colors.background),
        foreground: myrgb(colors.foreground),
        cursor: myrgb(colors.cursor),
        colors: [
            myrgb(colors.color0),
            myrgb(colors.color1),
            myrgb(colors.color2),
            myrgb(colors.color3),
            myrgb(colors.color4),
            myrgb(colors.color5),
            myrgb(colors.color6),
            myrgb(colors.color7),
            myrgb(colors.color8),
            myrgb(colors.color9),
            myrgb(colors.color10),
            myrgb(colors.color11),
            myrgb(colors.color12),
            myrgb(colors.color13),
            myrgb(colors.color14),
            myrgb(colors.color15),
        ],
    })
}

/// Mean color of the image (theme-sync.sh's AVGHEX): average of the RGB
/// bytes the configured wallust backend produces for the image.
pub fn average_color(image: &Path) -> Result<Rgb> {
    let conf = load_config()?;
    let bytes = conf
        .backend
        .main()(image)
        .context("wallust backend failed")?;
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
    anyhow::ensure!(n > 0, "wallust backend returned no pixels");
    Ok(Rgb::new((r / n) as u8, (g / n) as u8, (b / n) as u8))
}

/// Day branch: light background from the image mean (85% white), foreground
/// from the same hue at lightness 0.15, accent = color5, muted = 50% mix
/// of accent and background, then the contrast guard.
pub fn derive_day(p: &Palette, avg: Rgb) -> ThemeColors {
    let ch = |c: u8| -> u8 {
        round_half_even(c as f64 * 0.15 + 255.0 * 0.85).clamp(0, 255) as u8
    };
    let bg = Rgb::new(ch(avg.r), ch(avg.g), ch(avg.b));
    let (h, _l, s) = avg.to_hls();
    let fg = Rgb::from_hls(h, 0.15, s.min(0.5));
    let accent = p.colors[5];
    let muted = accent.mix(bg, 0.5);
    let (accent, muted) = contrast_guard(bg, fg, accent, muted, false);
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
pub fn derive_night(p: &Palette) -> ThemeColors {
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
