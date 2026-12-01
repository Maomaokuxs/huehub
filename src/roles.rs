//! Map a theme's colors onto the role values a KDE color scheme needs.
//!
//! Roles that have a direct wallust counterpart use that color verbatim
//! (primary = ACCENT, surfaces derive from BG, text from FG); the rest
//! are deterministic mixes of the theme colors. There is no Monet/HCT
//! remapping: the scheme colors *are* the wallust colors.
//!
//! The semantic colors (link / negative / positive / visited) have no
//! wallust counterpart; they use the fixed values observed in the
//! generated schemes on this machine, per light/dark scheme. The
//! "neutral" is the exception: it follows the accent (same hue and
//! saturation, lightness set per role) instead of a fixed orange, so a
//! selected tab or neutral indicator matches the wallpaper instead of
//! always showing orange.

use crate::color::Rgb;
use crate::theme::ThemeColors;

#[derive(Debug, Clone)]
pub struct Roles {
    pub primary: Rgb,
    pub on_primary: Rgb,
    pub primary_hover: Rgb,
    pub view_bg: Rgb,
    pub window_bg: Rgb,
    pub button_bg: Rgb,
    pub button_alt_bg: Rgb,
    pub on_surface: Rgb,
    pub on_surface_variant: Rgb,
    pub inactive_fg: Rgb,
    pub active_fg: Rgb,
    pub link: Rgb,
    pub neg: Rgb,
    pub neu: Rgb,
    pub pos: Rgb,
    pub vis: Rgb,
    pub sel_link: Rgb,
    pub sel_neg: Rgb,
    pub sel_neu: Rgb,
    pub sel_pos: Rgb,
    pub sel_vis: Rgb,
}

const WHITE: Rgb = Rgb::new(255, 255, 255);
const BLACK: Rgb = Rgb::new(0, 0, 0);

fn hex(s: &str) -> Rgb {
    Rgb::from_hex(s).expect("hardcoded hex")
}

pub fn roles_for(t: &ThemeColors, light: bool) -> Roles {
    let bg = t.bg;
    let fg = t.fg;
    let primary = t.accent;

    // Surface ladder: view is the brightest (light) / darkest (dark) end,
    // then window, button, button-alt. One rule works for both schemes
    // because FG is dark in light mode and light in dark mode.
    let (view_bg, window_bg, button_bg, button_alt_bg) = if light {
        (
            bg.mix(WHITE, 0.35),
            bg.mix(fg, 0.04),
            bg.mix(fg, 0.09),
            bg.mix(fg, 0.16),
        )
    } else {
        (
            bg.mix(BLACK, 0.25),
            bg.mix(fg, 0.04),
            bg.mix(fg, 0.10),
            bg.mix(fg, 0.18),
        )
    };

    let on_primary = if light {
        primary.mix(WHITE, 0.85)
    } else {
        primary.mix(BLACK, 0.80)
    };
    let primary_hover = if light {
        primary.mix(window_bg, 0.85)
    } else {
        primary.mix(window_bg, 0.60)
    };

    let on_surface = fg.mix(bg, 0.08);
    let on_surface_variant = fg.mix(bg, 0.25);
    let inactive_fg = fg.mix(bg, 0.40);
    let active_fg = if light {
        fg.mix(BLACK, 0.75)
    } else {
        fg.mix(WHITE, 0.85)
    };

    let link = if light { hex("#006787") } else { hex("#45A8D2") };
    let (neg, pos, vis, sel_link, sel_neg, sel_pos, sel_vis) = if light {
        (
            hex("#B12F0F"),
            hex("#006F1E"),
            hex("#913E8B"),
            hex("#62C1EC"),
            hex("#FD6441"),
            hex("#94F992"),
            hex("#FE9DF1"),
        )
    } else {
        (
            hex("#FF7352"),
            hex("#50B254"),
            hex("#D97DCF"),
            hex("#1189B1"),
            hex("#9C1F00"),
            hex("#0E7C25"),
            hex("#752471"),
        )
    };

    // Neutral follows the accent (same hue/saturation), with a different
    // lightness per role — foreground and background must not share one
    // value:
    //  - general `neu` is text on the (light/dark) surfaces: dark in
    //    light mode, light in dark mode;
    //  - `sel_neu` is text on the mid-tone accent background: light in
    //    both modes. Chrome lightens the Selection ForegroundNeutral by
    //    ~0.14 lightness for the selected-tab background, so `sel_neu`
    //    must stay well below near-white or the tab highlight disappears
    //    into the tab bar; it must also stay clear of the accent's own
    //    lightness or the on-accent text becomes unreadable.
    let (neu, sel_neu) = {
        let (h, _l, s) = primary.to_hls();
        if light {
            // sel_neu 0.75 proved too pale: Chrome's lightened tab came out
            // almost identical to the panel background, so the selected tab
            // was barely distinguishable. 0.85 keeps the tab a clear light
            // accent tint (and reads better on the accent, 2.7:1).
            (Rgb::from_hls(h, 0.25, s), Rgb::from_hls(h, 0.85, s))
        } else {
            (Rgb::from_hls(h, 0.75, s), Rgb::from_hls(h, 0.80, s))
        }
    };

    Roles {
        primary,
        on_primary,
        primary_hover,
        view_bg,
        window_bg,
        button_bg,
        button_alt_bg,
        on_surface,
        on_surface_variant,
        inactive_fg,
        active_fg,
        link,
        neg,
        neu,
        pos,
        vis,
        sel_link,
        sel_neg,
        sel_neu,
        sel_pos,
        sel_vis,
    }
}
