//! GTK distribution: the hud-breeze `colors.css` files, ported from
//! `theme-gtk-sync.py` (which read the central palette and wrote the
//! breeze `@define-color` variables). huehub now computes the same
//! variables from its own [`crate::theme::ThemeColors`] and writes the
//! same files, so one `huehub apply` distributes to KDE (.colors)
//! AND GTK (colors.css).
//!
//! The hud-breeze theme itself is only Breeze shapes plus
//! `@import 'colors.css'` — it carries no hardcoded colors outside
//! colors.css — so writing the same colors.css makes the theme behave
//! identically. The variable order (`VAR_ORDER`) and every
//! mixing/derivation formula are copied verbatim from
//! `theme-gtk-sync.py`; the generated files are byte-identical to the
//! Python script's output (including its header comment line).

use crate::color::{round_half_even, Rgb};
use crate::theme::ThemeColors;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const THEME_NAME: &str = "hud-breeze";

/// Variable order follows the breeze template (kept stable for diffing).
/// Copied verbatim from theme-gtk-sync.py's VAR_ORDER.
pub const VAR_ORDER: [&str; 84] = [
    "borders_breeze",
    "content_view_bg_breeze",
    "error_color_backdrop_breeze",
    "error_color_breeze",
    "error_color_insensitive_backdrop_breeze",
    "error_color_insensitive_breeze",
    "insensitive_base_color_breeze",
    "insensitive_base_fg_color_breeze",
    "insensitive_bg_color_breeze",
    "insensitive_borders_breeze",
    "insensitive_fg_color_breeze",
    "insensitive_selected_bg_color_breeze",
    "insensitive_selected_fg_color_breeze",
    "insensitive_unfocused_bg_color_breeze",
    "insensitive_unfocused_fg_color_breeze",
    "insensitive_unfocused_selected_bg_color_breeze",
    "insensitive_unfocused_selected_fg_color_breeze",
    "link_color_breeze",
    "link_visited_color_breeze",
    "success_color_backdrop_breeze",
    "success_color_breeze",
    "success_color_insensitive_backdrop_breeze",
    "success_color_insensitive_breeze",
    "theme_base_color_breeze",
    "theme_bg_color_breeze",
    "theme_button_background_backdrop_breeze",
    "theme_button_background_backdrop_insensitive_breeze",
    "theme_button_background_insensitive_breeze",
    "theme_button_background_normal_breeze",
    "theme_button_decoration_focus_backdrop_breeze",
    "theme_button_decoration_focus_backdrop_insensitive_breeze",
    "theme_button_decoration_focus_breeze",
    "theme_button_decoration_focus_insensitive_breeze",
    "theme_button_decoration_hover_backdrop_breeze",
    "theme_button_decoration_hover_backdrop_insensitive_breeze",
    "theme_button_decoration_hover_breeze",
    "theme_button_decoration_hover_insensitive_breeze",
    "theme_button_foreground_active_backdrop_breeze",
    "theme_button_foreground_active_backdrop_insensitive_breeze",
    "theme_button_foreground_active_breeze",
    "theme_button_foreground_active_insensitive_breeze",
    "theme_button_foreground_backdrop_breeze",
    "theme_button_foreground_backdrop_insensitive_breeze",
    "theme_button_foreground_insensitive_breeze",
    "theme_button_foreground_normal_breeze",
    "theme_fg_color_breeze",
    "theme_header_background_backdrop_breeze",
    "theme_header_background_breeze",
    "theme_header_background_light_breeze",
    "theme_header_foreground_backdrop_breeze",
    "theme_header_foreground_breeze",
    "theme_header_foreground_insensitive_backdrop_breeze",
    "theme_header_foreground_insensitive_breeze",
    "theme_hovering_selected_bg_color_breeze",
    "theme_selected_bg_color_breeze",
    "theme_selected_fg_color_breeze",
    "theme_text_color_breeze",
    "theme_titlebar_background_backdrop_breeze",
    "theme_titlebar_background_breeze",
    "theme_titlebar_background_light_breeze",
    "theme_titlebar_foreground_backdrop_breeze",
    "theme_titlebar_foreground_breeze",
    "theme_titlebar_foreground_insensitive_backdrop_breeze",
    "theme_titlebar_foreground_insensitive_breeze",
    "theme_unfocused_base_color_breeze",
    "theme_unfocused_bg_color_breeze",
    "theme_unfocused_fg_color_breeze",
    "theme_unfocused_selected_bg_color_alt_breeze",
    "theme_unfocused_selected_bg_color_breeze",
    "theme_unfocused_selected_fg_color_breeze",
    "theme_unfocused_text_color_breeze",
    "theme_unfocused_view_bg_color_breeze",
    "theme_unfocused_view_text_color_breeze",
    "theme_view_active_decoration_color_breeze",
    "theme_view_hover_decoration_color_breeze",
    "tooltip_background_breeze",
    "tooltip_border_breeze",
    "tooltip_text_breeze",
    "unfocused_borders_breeze",
    "unfocused_insensitive_borders_breeze",
    "warning_color_backdrop_breeze",
    "warning_color_breeze",
    "warning_color_insensitive_backdrop_breeze",
    "warning_color_insensitive_breeze",
];

/// theme-gtk-sync.py `mix()`: per channel `a + (b - a) * t`,
/// Python `round()` (round-half-even), clamped to 0..=255.
fn gtk_mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let ch = |x: u8, y: u8| -> u8 {
        round_half_even(x as f64 + (y as f64 - x as f64) * t).clamp(0, 255) as u8
    };
    Rgb::new(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b))
}

/// theme-gtk-sync.py `build_vars()`: the full breeze variable set.
/// `dark` is the theme mode (false = light). Panics if any variable
/// in VAR_ORDER is missing, like the Python AssertionError.
fn build_vars(bg: Rgb, fg: Rgb, accent: Rgb, dark: bool) -> HashMap<&'static str, Rgb> {
    let black = Rgb::new(0, 0, 0);
    let white = Rgb::new(255, 255, 255);
    let base = if dark {
        gtk_mix(bg, black, 0.30)
    } else {
        gtk_mix(bg, white, 0.55)
    };
    // Text on selection: whichever of fg/bg contrasts more with the accent.
    let sel_fg = if accent.contrast_ratio(fg) >= accent.contrast_ratio(bg) {
        fg
    } else {
        bg
    };
    let ins_fg = gtk_mix(bg, fg, 0.40);
    let ins_base_fg = gtk_mix(bg, fg, 0.52);
    let borders = gtk_mix(bg, fg, 0.22);
    let btn_bg = gtk_mix(bg, fg, 0.07);

    let (error, warning, success, link, link_v) = if dark {
        (
            Rgb::new(255, 110, 129), // #ff6e81
            Rgb::new(255, 115, 74),  // #ff734a
            Rgb::new(100, 176, 70),  // #64b046
            Rgb::new(111, 159, 231), // #6f9fe7
            Rgb::new(217, 125, 207), // #d97dcf
        )
    } else {
        (
            Rgb::new(224, 27, 36),  // #e01b24
            Rgb::new(230, 97, 0),   // #e66100
            Rgb::new(46, 194, 126), // #2ec27e
            Rgb::new(28, 113, 216), // #1c71d8
            Rgb::new(145, 65, 172), // #9141ac
        )
    };

    let mut v: HashMap<&'static str, Rgb> = HashMap::new();
    v.insert("borders_breeze", borders);
    v.insert("content_view_bg_breeze", base);
    v.insert("error_color_backdrop_breeze", error);
    v.insert("error_color_breeze", error);
    v.insert(
        "error_color_insensitive_backdrop_breeze",
        gtk_mix(bg, error, 0.50),
    );
    v.insert(
        "error_color_insensitive_breeze",
        gtk_mix(bg, error, 0.50),
    );
    v.insert("insensitive_base_color_breeze", base);
    v.insert("insensitive_base_fg_color_breeze", ins_base_fg);
    v.insert("insensitive_bg_color_breeze", bg);
    v.insert("insensitive_borders_breeze", gtk_mix(bg, fg, 0.13));
    v.insert("insensitive_fg_color_breeze", ins_fg);
    v.insert(
        "insensitive_selected_bg_color_breeze",
        gtk_mix(bg, accent, 0.30),
    );
    v.insert("insensitive_selected_fg_color_breeze", ins_fg);
    v.insert("insensitive_unfocused_bg_color_breeze", bg);
    v.insert("insensitive_unfocused_fg_color_breeze", ins_fg);
    v.insert(
        "insensitive_unfocused_selected_bg_color_breeze",
        gtk_mix(bg, accent, 0.30),
    );
    v.insert("insensitive_unfocused_selected_fg_color_breeze", ins_fg);
    v.insert("link_color_breeze", link);
    v.insert("link_visited_color_breeze", link_v);
    v.insert("success_color_backdrop_breeze", success);
    v.insert("success_color_breeze", success);
    v.insert(
        "success_color_insensitive_backdrop_breeze",
        gtk_mix(bg, success, 0.50),
    );
    v.insert(
        "success_color_insensitive_breeze",
        gtk_mix(bg, success, 0.50),
    );
    v.insert("theme_base_color_breeze", base);
    v.insert("theme_bg_color_breeze", bg);
    v.insert("theme_button_background_backdrop_breeze", bg);
    v.insert(
        "theme_button_background_backdrop_insensitive_breeze",
        bg,
    );
    v.insert("theme_button_background_insensitive_breeze", bg);
    v.insert("theme_button_background_normal_breeze", btn_bg);
    v.insert("theme_button_decoration_focus_backdrop_breeze", accent);
    v.insert(
        "theme_button_decoration_focus_backdrop_insensitive_breeze",
        gtk_mix(bg, accent, 0.50),
    );
    v.insert("theme_button_decoration_focus_breeze", accent);
    v.insert(
        "theme_button_decoration_focus_insensitive_breeze",
        gtk_mix(bg, accent, 0.50),
    );
    v.insert("theme_button_decoration_hover_backdrop_breeze", accent);
    v.insert(
        "theme_button_decoration_hover_backdrop_insensitive_breeze",
        gtk_mix(bg, accent, 0.50),
    );
    v.insert("theme_button_decoration_hover_breeze", accent);
    v.insert(
        "theme_button_decoration_hover_insensitive_breeze",
        gtk_mix(bg, accent, 0.50),
    );
    v.insert("theme_button_foreground_active_backdrop_breeze", fg);
    v.insert(
        "theme_button_foreground_active_backdrop_insensitive_breeze",
        ins_fg,
    );
    v.insert("theme_button_foreground_active_breeze", sel_fg);
    v.insert(
        "theme_button_foreground_active_insensitive_breeze",
        ins_fg,
    );
    v.insert("theme_button_foreground_backdrop_breeze", fg);
    v.insert(
        "theme_button_foreground_backdrop_insensitive_breeze",
        ins_fg,
    );
    v.insert("theme_button_foreground_insensitive_breeze", ins_fg);
    v.insert("theme_button_foreground_normal_breeze", fg);
    v.insert("theme_fg_color_breeze", fg);
    v.insert("theme_header_background_backdrop_breeze", bg);
    v.insert("theme_header_background_breeze", bg);
    v.insert("theme_header_background_light_breeze", bg);
    v.insert("theme_header_foreground_backdrop_breeze", fg);
    v.insert("theme_header_foreground_breeze", fg);
    v.insert("theme_header_foreground_insensitive_backdrop_breeze", fg);
    v.insert("theme_header_foreground_insensitive_breeze", fg);
    v.insert(
        "theme_hovering_selected_bg_color_breeze",
        gtk_mix(accent, fg, 0.30),
    );
    v.insert("theme_selected_bg_color_breeze", accent);
    v.insert("theme_selected_fg_color_breeze", sel_fg);
    v.insert("theme_text_color_breeze", fg);
    v.insert("theme_titlebar_background_backdrop_breeze", bg);
    v.insert("theme_titlebar_background_breeze", bg);
    v.insert("theme_titlebar_background_light_breeze", bg);
    v.insert("theme_titlebar_foreground_backdrop_breeze", fg);
    v.insert("theme_titlebar_foreground_breeze", fg);
    v.insert("theme_titlebar_foreground_insensitive_backdrop_breeze", fg);
    v.insert("theme_titlebar_foreground_insensitive_breeze", fg);
    v.insert("theme_unfocused_base_color_breeze", base);
    v.insert("theme_unfocused_bg_color_breeze", bg);
    v.insert("theme_unfocused_fg_color_breeze", fg);
    v.insert(
        "theme_unfocused_selected_bg_color_alt_breeze",
        gtk_mix(bg, accent, 0.38),
    );
    v.insert(
        "theme_unfocused_selected_bg_color_breeze",
        gtk_mix(bg, accent, 0.38),
    );
    v.insert("theme_unfocused_selected_fg_color_breeze", fg);
    v.insert("theme_unfocused_text_color_breeze", fg);
    v.insert("theme_unfocused_view_bg_color_breeze", bg);
    v.insert("theme_unfocused_view_text_color_breeze", ins_base_fg);
    v.insert(
        "theme_view_active_decoration_color_breeze",
        gtk_mix(bg, accent, 0.45),
    );
    v.insert(
        "theme_view_hover_decoration_color_breeze",
        gtk_mix(bg, accent, 0.45),
    );
    v.insert("tooltip_background_breeze", gtk_mix(bg, fg, 0.05));
    v.insert("tooltip_border_breeze", gtk_mix(bg, fg, 0.32));
    v.insert("tooltip_text_breeze", fg);
    v.insert("unfocused_borders_breeze", gtk_mix(bg, fg, 0.18));
    v.insert(
        "unfocused_insensitive_borders_breeze",
        gtk_mix(bg, fg, 0.13),
    );
    v.insert("warning_color_backdrop_breeze", warning);
    v.insert("warning_color_breeze", warning);
    v.insert(
        "warning_color_insensitive_backdrop_breeze",
        gtk_mix(bg, warning, 0.50),
    );
    v.insert(
        "warning_color_insensitive_breeze",
        gtk_mix(bg, warning, 0.50),
    );

    for k in VAR_ORDER {
        assert!(v.contains_key(k), "missing breeze var: {k}");
    }
    v
}

/// theme-gtk-sync.py `write_colors_css()`: header comment plus one
/// `@define-color` per line, in VAR_ORDER, trailing newline.
fn render_colors_css(vars: &HashMap<&'static str, Rgb>) -> String {
    let mut out =
        String::from("/* generated by theme-gtk-sync.py — do not edit by hand */\n");
    for k in VAR_ORDER {
        let v = vars.get(k).expect("missing breeze var");
        out.push_str(&format!("@define-color {k} {};\n", v.to_hex()));
    }
    out
}

fn theme_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("no home dir")?;
    Ok(home.join(".local/share/themes/hud-breeze"))
}

/// theme-gtk-sync.py `ensure_settings_ini()`: idempotently set
/// `gtk-theme-name=hud-breeze` (line-based, keeps the rest).
fn ensure_settings_ini(path: &Path) -> Result<()> {
    let lines: Vec<String> = match std::fs::read_to_string(path) {
        Ok(text) => text.lines().map(str::to_string).collect(),
        Err(_) => vec!["[Settings]".to_string()],
    };
    let mut out: Vec<String> = Vec::new();
    let mut seen_settings = false;
    let mut done = false;
    for ln in &lines {
        let s = ln.trim();
        if s == "[Settings]" {
            seen_settings = true;
            out.push(ln.clone());
            continue;
        }
        if s.starts_with("gtk-theme-name") {
            out.push(format!("gtk-theme-name={THEME_NAME}"));
            done = true;
            continue;
        }
        out.push(ln.clone());
    }
    if !done {
        if seen_settings {
            // Python uses out.index("[Settings]") (exact match); fall
            // back to the first trimmed-"[Settings]" line if a line
            // carries trailing whitespace (never happens in practice).
            if let Some(idx) = out.iter().position(|l| l == "[Settings]") {
                out.insert(idx + 1, format!("gtk-theme-name={THEME_NAME}"));
            } else if let Some(idx) = out.iter().position(|l| l.trim() == "[Settings]") {
                out.insert(idx + 1, format!("gtk-theme-name={THEME_NAME}"));
            } else {
                out.insert(0, format!("gtk-theme-name={THEME_NAME}"));
            }
        } else {
            let mut new = vec![
                "[Settings]".to_string(),
                format!("gtk-theme-name={THEME_NAME}"),
            ];
            new.extend(out);
            out = new;
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, out.join("\n") + "\n")?;
    Ok(())
}

/// theme-gtk-sync.py `set_gsettings_theme()`: `gsettings set
/// org.gnome.desktop.interface gtk-theme hud-breeze`, 10s timeout.
/// A failure is only warned about, never fatal (same as the Python
/// script).
fn set_gsettings_theme() {
    let spawn = Command::new("gsettings")
        .args([
            "set",
            "org.gnome.desktop.interface",
            "gtk-theme",
            THEME_NAME,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawn {
        Ok(c) => c,
        Err(e) => {
            eprintln!("huehub: gsettings skipped ({e})");
            return;
        }
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    eprintln!("huehub: gsettings skipped (exit {status})");
                }
                return;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    eprintln!("huehub: gsettings skipped (timeout)");
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                eprintln!("huehub: gsettings skipped ({e})");
                return;
            }
        }
    }
}

/// Distribute the requested mode's theme colors to GTK (hud-breeze):
/// write both `colors.css` files, ensure `gtk-theme-name=hud-breeze`
/// in both settings.ini files, and set the gsettings theme.
/// `light` is the requested mode (false = dark), matching the
/// `--light`/`--dark` flag the Python script used to receive.
pub fn distribute_gtk(tc: &ThemeColors, light: bool) -> Result<()> {
    let dark = !light;
    let vars = build_vars(tc.bg, tc.fg, tc.accent, dark);
    let css = render_colors_css(&vars);
    let dir = theme_dir()?;
    for sub in ["gtk-3.0", "gtk-4.0"] {
        let d = dir.join(sub);
        std::fs::create_dir_all(&d)
            .with_context(|| format!("cannot create {}", d.display()))?;
        std::fs::write(d.join("colors.css"), &css)
            .with_context(|| format!("cannot write {}", d.join("colors.css").display()))?;
    }
    let home = dirs::home_dir().context("no home dir")?;
    for sub in ["gtk-3.0", "gtk-4.0"] {
        ensure_settings_ini(&home.join(".config").join(sub).join("settings.ini"))?;
    }
    set_gsettings_theme();
    println!(
        "huehub: hud-breeze colors written ({}) bg={} fg={} accent={}",
        if dark { "dark" } else { "light" },
        tc.bg.to_hex(),
        tc.fg.to_hex(),
        tc.accent.to_hex()
    );
    Ok(())
}
