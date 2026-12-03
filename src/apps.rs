//! App distributors: the per-application color configs, plus the central
//! `global-palette.env`. This is theme-sync.sh sections 2 (central DB) and
//! 3 (distribution) ported to Rust, so huehub is the single source and the
//! palette is extracted exactly once.
//!
//! Byte-for-byte rules (verified against the script's outputs):
//! * Palette hex is passed through unchanged (wallust writes UPPERCASE).
//!   Derived (computed) colors are lowercase (Python `%02x`). [`hex_for`]
//!   picks the right spelling: the raw string when the derived value
//!   equals the raw input, lowercase otherwise.
//! * `color0..15` lists are in `jq to_entries` order (lexicographic):
//!   color0, color1, color10..color15, color2..color9.
//! * Starship's palette slice is numeric order, color0..color7 only.
//! * The kitty contrast guard only darkens (never lightens), matching
//!   the script exactly — including the dark-mode quirk where mid-tones
//!   darken to near-black because darkening lowers contrast against a
//!   dark background. That is the script's current behavior, preserved
//!   here; fixing the guard is a separate decision.
//! * Files are written atomically (temp file in the same directory, then
//!   rename), matching the script's staging.

use crate::color::{round_half_even, Rgb};
use crate::theme::{Palette, ThemeColors};
use anyhow::{Context, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::os::unix::fs::FileTypeExt;
use std::process::Command;

/// Hex spelling: the raw string when the derived value equals the raw
/// input (unmodified by the derivation, so the script kept the palette's
/// original case), otherwise lowercase (a computed value, Python `%02x`).
fn hex_for(derived: Rgb, raw: Rgb, raw_str: &str) -> String {
    if derived == raw {
        raw_str.to_string()
    } else {
        derived.to_hex()
    }
}

/// The raw source of a derived color, for [`hex_for`]. `None` means the
/// value is always computed (day bg/fg/muted), so it is lowercase.
fn raw_of(pal: &Palette, light: bool, which: &str) -> Option<(Rgb, String)> {
    if light {
        match which {
            "accent" => Some((pal.colors[5], pal.colors_hex[5].clone())),
            _ => None,
        }
    } else {
        match which {
            "bg" => Some((pal.background, pal.background_hex.clone())),
            "fg" => Some((pal.foreground, pal.foreground_hex.clone())),
            "accent" => Some((pal.colors[4], pal.colors_hex[4].clone())),
            "muted" => Some((pal.colors[8], pal.colors_hex[8].clone())),
            _ => None,
        }
    }
}

fn hex_bg(tc: &ThemeColors, pal: &Palette, light: bool) -> String {
    match raw_of(pal, light, "bg") {
        Some((r, s)) => hex_for(tc.bg, r, &s),
        None => tc.bg.to_hex(),
    }
}
fn hex_fg(tc: &ThemeColors, pal: &Palette, light: bool) -> String {
    match raw_of(pal, light, "fg") {
        Some((r, s)) => hex_for(tc.fg, r, &s),
        None => tc.fg.to_hex(),
    }
}
fn hex_accent(tc: &ThemeColors, pal: &Palette, light: bool) -> String {
    match raw_of(pal, light, "accent") {
        Some((r, s)) => hex_for(tc.accent, r, &s),
        None => tc.accent.to_hex(),
    }
}
fn hex_muted(tc: &ThemeColors, pal: &Palette, light: bool) -> String {
    match raw_of(pal, light, "muted") {
        Some((r, s)) => hex_for(tc.muted, r, &s),
        None => tc.muted.to_hex(),
    }
}

/// Lexicographic color order (jq `to_entries`): 0, 1, 10-15, 2-9.
const LEX_ORDER: [usize; 16] = [0, 1, 10, 11, 12, 13, 14, 15, 2, 3, 4, 5, 6, 7, 8, 9];

fn home() -> Result<PathBuf> {
    dirs::home_dir().context("no home dir")
}

fn cache_by_mgr() -> Result<PathBuf> {
    Ok(home()?.join(".cache/by-mgr"))
}

fn target_dir() -> Result<PathBuf> {
    let d = cache_by_mgr()?.join("hellwal");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

/// Atomic write: temp file in the same directory, then rename.
fn write_atomic(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!(
        "tmp.{}",
        std::process::id()
    ));
    {
        let mut f = std::fs::File::create(&tmp)
            .with_context(|| format!("cannot write {}", tmp.display()))?;
        f.write_all(content.as_bytes())?;
        f.sync_all().ok();
    }
    std::fs::rename(&tmp, path)
        .with_context(|| format!("cannot publish {}", path.display()))?;
    Ok(())
}

fn write_atomic_bytes(path: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)
            .with_context(|| format!("cannot write {}", tmp.display()))?;
        f.write_all(content)?;
        f.sync_all().ok();
    }
    std::fs::rename(&tmp, path)
        .with_context(|| format!("cannot publish {}", path.display()))?;
    Ok(())
}

/// Central palette DB: `~/.cache/by-mgr/hellwal/global-palette.env`.
/// BG/FG/ACCENT/MUTED first, then color0..15 in lexicographic order,
/// each followed by its `_RGB` triplet line.
pub fn write_global_palette_env(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<PathBuf> {
    let bg = hex_bg(tc, pal, light);
    let fg = hex_fg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let mut lines: Vec<String> = Vec::new();
    let push = |key: &str, hex: &str, lines: &mut Vec<String>| {
        lines.push(format!("{key}=\"{hex}\""));
        if let Some(c) = Rgb::from_hex(hex) {
            lines.push(format!("{key}_RGB=\"{}\"", c.to_csv()));
        }
    };
    push("BG", &bg, &mut lines);
    push("FG", &fg, &mut lines);
    push("ACCENT", &acc, &mut lines);
    push("MUTED", &mut_, &mut lines);
    for i in LEX_ORDER {
        let key = format!("COLOR{i}");
        push(&key, &pal.colors_hex[i], &mut lines);
    }
    let path = target_dir()?.join("global-palette.env");
    let mut content = lines.join("\n");
    content.push('\n');
    write_atomic(&path, &content)?;
    Ok(path)
}

/// Niri: `color-niri.kdl` (focus-ring accent/muted, fixed black shadow).
pub fn write_niri(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<()> {
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let content = format!(
        "layout {{\n    focus-ring {{\n        active-color \"{acc}\"\n        inactive-color \"{mut_}\"\n    }}\n    shadow {{\n        color \"#00000099\"\n    }}\n}}\n"
    );
    write_atomic(&target_dir()?.join("color-niri.kdl"), &content)
}

/// Waybar: `color-waybar.css` in the real waybar dir, plus the
/// `style_base.css` template rewritten to `~/.config/waybar/style.css`.
/// Returns the color css path (fcitx5 sync needs it as WAYBAR_CSS).
pub fn write_waybar(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<PathBuf> {
    let bg = hex_bg(tc, pal, light);
    let fg = hex_fg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let style_css = home()?.join(".config/waybar/style.css");
    let dir = std::fs::canonicalize(&style_css)
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| home().map(|h| h.join(".config/waybar")).unwrap_or_default());
    let css = format!(
        "@define-color bg {bg};\n@define-color fg {fg};\n@define-color accent {acc};\n@define-color muted {mut_};\n"
    );
    let css_path = dir.join("color-waybar.css");
    write_atomic(&css_path, &css)?;
    // Template rewrite (same as the script): style_base.css -> style.css.
    let base = dir.join("style_base.css");
    if base.is_file() {
        let bytes = std::fs::read(&base)?;
        write_atomic_bytes(&style_css, &bytes)?;
    }
    Ok(css_path)
}

/// Rofi: `color-rofi.rasi`.
pub fn write_rofi(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<()> {
    let bg = hex_bg(tc, pal, light);
    let fg = hex_fg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let content = format!("* {{ bg: {bg}; fg: {fg}; accent: {acc}; muted: {mut_}; }}\n");
    write_atomic(&target_dir()?.join("color-rofi.rasi"), &content)
}

/// Cava: `~/.config/cava/config` (background BG, foreground ACCENT).
pub fn write_cava(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<()> {
    let bg = hex_bg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let content = format!(
        "[input]\nmethod = pulse\nsource = auto\n[color]\nbackground = '{bg}'\nforeground = '{acc}'\n"
    );
    write_atomic(&home()?.join(".config/cava/config"), &content)
}

/// Mako: full `~/.config/mako/config` + archived `color-mako.conf` slice.
pub fn write_mako(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<()> {
    let bg = hex_bg(tc, pal, light);
    let fg = hex_fg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let content = format!(
        "background-color={bg}\ntext-color={fg}\nborder-color={acc}\nprogress-color=over {acc}\nborder-size=2\nborder-radius=9\npadding=12\nmargin=18\nfont=JetBrainsMono Nerd Font 11\ndefault-timeout=5000\nmax-visible=5\n\n[urgency=low]\nborder-color={mut_}\ndefault-timeout=3000\n\n[urgency=critical]\nborder-color={fg}\nbackground-color={acc}\ntext-color={bg}\ndefault-timeout=0\n\n[summary=\"本地系统消息服务\"]\ninvisible=1\n"
    );
    write_atomic(&home()?.join(".config/mako/config"), &content)?;
    let slice = format!(
        "background-color={bg}\ntext-color={fg}\nborder-color={mut_}\nprogress-color=over {acc}\n"
    );
    write_atomic(&target_dir()?.join("color-mako.conf"), &slice)
}

/// Neovim: `~/.config/nvim/lua/utils/theme_colors.lua`.
pub fn write_neovim(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<()> {
    let bg = hex_bg(tc, pal, light);
    let fg = hex_fg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let content = format!(
        "local M = {{}}\nM.bg = \"{bg}\"; M.fg = \"{fg}\"; M.accent = \"{acc}\"; M.muted = \"{mut_}\"\nreturn M\n"
    );
    write_atomic(
        &home()?.join(".config/nvim/lua/utils/theme_colors.lua"),
        &content,
    )
}

/// Starship: `color-starship.toml` (palette slice, color0..color7 numeric)
/// plus `~/.config/starship.toml` (base template + slice). Skipped when
/// no base template exists, like the script.
pub fn write_starship(tc: &ThemeColors, pal: &Palette, light: bool) -> Result<()> {
    let bg = hex_bg(tc, pal, light);
    let fg = hex_fg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let mut slice = String::from("[palettes.hellwal]\n");
    slice.push_str(&format!("bg = \"{bg}\"\nfg = \"{fg}\"\naccent = \"{acc}\"\nmuted = \"{mut_}\"\n"));
    for i in 0..8 {
        slice.push_str(&format!("color{i} = \"{}\"\n", pal.colors_hex[i]));
    }
    write_atomic(&target_dir()?.join("color-starship.toml"), &slice)?;
    let base = {
        let a = home()?.join(".config/starship_base.toml");
        let b = home()?.join(".config/by-mgr/templates/starship_base.toml");
        if a.is_file() {
            Some(a)
        } else if b.is_file() {
            Some(b)
        } else {
            None
        }
    };
    if let Some(base) = base {
        let base_bytes = std::fs::read(&base)?;
        let mut out = base_bytes;
        out.extend_from_slice(slice.as_bytes());
        write_atomic_bytes(&home()?.join(".config/starship.toml"), &out)?;
    }
    Ok(())
}

/// Hyprlock: `~/.config/hypr/hyprlock.conf`. Monitors from `niri msg`
/// (fallback eDP-1); the password field only on the focused monitor.
/// `rgb()` takes the hex without `#`, in the palette's original case.
fn niri_monitors() -> (Vec<String>, String) {
    let mut mons: Vec<String> = Vec::new();
    if let Ok(out) = Command::new("timeout")
        .args(["5", "niri", "msg", "outputs"])
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            // `Output "eDP-1" (eDP-1)`: the script's sed takes the
            // parenthesised connector.
            if let Some(l) = line.find('(') {
                if let Some(r) = line.find(')') {
                    if l < r {
                        let conn = line[l + 1..r].trim().to_string();
                        if !conn.is_empty() && !mons.contains(&conn) {
                            mons.push(conn);
                        }
                    }
                }
            }
        }
    }
    if mons.is_empty() {
        mons.push("eDP-1".to_string());
    }
    let focus = Command::new("timeout")
        .args(["5", "niri", "msg", "focused-output"])
        .output()
        .ok()
        .and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.find('(').and_then(|l| {
                text.find(')').map(|r| {
                    if l < r {
                        text[l + 1..r].trim().to_string()
                    } else {
                        String::new()
                    }
                })
            })
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "eDP-1".to_string());
    (mons, focus)
}

pub fn write_hyprlock(
    tc: &ThemeColors,
    pal: &Palette,
    light: bool,
    wallpaper: &Path,
) -> Result<()> {
    let bg = hex_bg(tc, pal, light);
    let fg = hex_fg(tc, pal, light);
    let acc = hex_accent(tc, pal, light);
    let mut_ = hex_muted(tc, pal, light);
    let (mons, focus) = niri_monitors();
    let mut out = String::from("# 由 theme-sync.sh 自动生成（多屏动态，密码框仅在焦点屏）\n\n");
    let strip = |h: &str| h.trim_start_matches('#').to_string();
    for mon in &mons {
        out.push_str(&format!(
            "# 背景: {mon}\nbackground {{\n    monitor = {mon}\n    path = {}\n    blur_passes = 3\n    blur_size = 8\n}}\n",
            wallpaper.display()
        ));
        if mon == &focus {
            out.push_str(&format!(
                "# 密码输入框（焦点屏）: {mon}\ninput-field {{\n    monitor = {mon}\n    size = 250, 50\n    outline_thickness = 2\n    dots_size = 0.2\n    dots_spacing = 0.6\n    dots_center = true\n    outer_color = rgb({})\n    inner_color = rgb({})\n    font_color = rgb({})\n    fade_on_empty = false\n    placeholder_text = <i>Password...</i>\n    hide_input = false\n    position = 0, -100\n    halign = center\n    valign = center\n}}\n",
                strip(&acc),
                strip(&bg),
                strip(&fg)
            ));
        }
        out.push_str(&format!(
            "# 时间: {mon}\nlabel {{\n    monitor = {mon}\n    text = cmd[update:1000] echo \"<b><big> $(date +\"%H:%M\") </big></b>\"\n    color = rgb({})\n    font_size = 94\n    font_family = JetBrainsMono Nerd Font\n    position = 0, 100\n    halign = center\n    valign = center\n}}\n\n# 日期: {mon}\nlabel {{\n    monitor = {mon}\n    text = cmd[update:60] echo \"<b>$(date +\"%Y 年 %m 月 %d 日  %A\")</b>\"\n    color = rgb({})\n    font_size = 18\n    font_family = JetBrainsMono Nerd Font\n    position = 0, 20\n    halign = center\n    valign = center\n}}\n\n",
            strip(&fg),
            strip(&mut_)
        ));
    }
    write_atomic(&home()?.join(".config/hypr/hyprlock.conf"), &out)
}

/// Kitty day background: 65% image mean + 35% white (lowercase, Python
/// `%02x`). Night falls back to the derived BG (the script's
/// `${KITTY_BG:-$BG}`).
fn kitty_bg(tc: &ThemeColors, pal: &Palette, light: bool, avg: Rgb) -> String {
    if light {
        let ch = |c: u8| -> u8 {
            round_half_even(c as f64 * 0.65 + 255.0 * 0.35).clamp(0, 255) as u8
        };
        Rgb::new(ch(avg.r), ch(avg.g), ch(avg.b)).to_hex()
    } else {
        hex_bg(tc, pal, light)
    }
}

/// The kitty contrast guard, ported from theme-sync.sh and fixed for
/// dark backgrounds. The script only darkened (never lightened): on a
/// dark background darkening a mid-tone closes the gap, so the loop never
/// reached the floor and fell back to near-black (cursor/color0/color3/
/// color4/color5/color11 at #000000~#010001, palette floor 1.3:1).
/// Now it tries darkening first (unchanged on light backgrounds), then
/// lightening (mix toward white) for dark backgrounds. If neither reaches
/// the floor, it keeps whichever end gives the higher contrast instead of
/// forcing near-black. Both directions preserve hue; only lightness moves.
fn darken(c: Rgb, t: f64) -> Rgb {
    let ch = |v: u8| -> u8 {
        round_half_even(v as f64 * (1.0 - t)).clamp(0, 255) as u8
    };
    Rgb::new(ch(c.r), ch(c.g), ch(c.b))
}

fn lighten(c: Rgb, t: f64) -> Rgb {
    let ch = |v: u8| -> u8 {
        round_half_even(v as f64 * (1.0 - t) + 255.0 * t).clamp(0, 255) as u8
    };
    Rgb::new(ch(c.r), ch(c.g), ch(c.b))
}

fn guard(c: Rgb, bg: Rgb, floor: f64) -> (Rgb, f64, bool) {
    let r0 = c.contrast_ratio(bg);
    if r0 >= floor {
        return (c, r0, false);
    }
    for i in 1..200 {
        let t = i as f64 * 0.005;
        let cand = darken(c, t);
        let r = cand.contrast_ratio(bg);
        if r >= floor {
            return (cand, r, true);
        }
    }
    for i in 1..200 {
        let t = i as f64 * 0.005;
        let cand = lighten(c, t);
        let r = cand.contrast_ratio(bg);
        if r >= floor {
            return (cand, r, true);
        }
    }
    let dark = darken(c, 0.995);
    let light = lighten(c, 0.995);
    let rd = dark.contrast_ratio(bg);
    let rl = light.contrast_ratio(bg);
    if rl > rd {
        (light, rl, true)
    } else {
        (dark, rd, true)
    }
}

/// Kitty: `color-kitty.conf` + contrast guard (darken on light
/// backgrounds, lighten on dark backgrounds; see `guard`). The guard
/// rewrites the file in place (same line order) and appends the summary
/// comment.
pub fn write_kitty(
    tc: &ThemeColors,
    pal: &Palette,
    light: bool,
    avg: Rgb,
) -> Result<()> {
    let fg = hex_fg(tc, pal, light);
    let kbg = kitty_bg(tc, pal, light, avg);
    let acc = hex_accent(tc, pal, light);
    let mut lines: Vec<String> = vec![
        "# Kitty color scheme - generated by theme-sync.sh".to_string(),
        format!("foreground {fg}"),
        format!("background {kbg}"),
        format!("cursor {acc}"),
        format!("selection_foreground {kbg}"),
        format!("selection_background {acc}"),
    ];
    for i in LEX_ORDER {
        lines.push(format!("color{i} {}", pal.colors_hex[i]));
    }
    // Guard: parse key/value pairs, adjust, rewrite in order.
    let mut vals: Vec<(String, String)> = Vec::new();
    for ln in &lines {
        let parts: Vec<&str> = ln.split_whitespace().collect();
        if parts.len() == 2 && parts[1].starts_with('#') {
            vals.push((parts[0].to_string(), parts[1].to_string()));
        }
    }
    let get = |key: &str| -> Rgb {
        vals.iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, v)| Rgb::from_hex(v))
            .unwrap_or(Rgb::new(0, 0, 0))
    };
    // `fixed` maps each key to the hex string to write: the original
    // string when the guard did not change the value (the script keeps
    // the palette's original case), the lowercase computed hex when it
    // darkened the value (Python `%02x`).
    let orig = |key: &str| -> String {
        vals.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let bg = get("background");
    let fg_rgb = get("foreground");
    let (new_fg, fg_r, fg_ch) = guard(fg_rgb, bg, 4.5);
    let fg_str = if fg_ch { new_fg.to_hex() } else { orig("foreground") };
    let mut fixed: Vec<(String, String)> = Vec::new();
    let mut pal_rs: Vec<f64> = Vec::new();
    for (k, v) in &vals {
        if let Some(idx) = k.strip_prefix("color") {
            if idx.parse::<usize>().is_ok() {
                let c = Rgb::from_hex(v).unwrap_or(Rgb::new(0, 0, 0));
                let (nc, r, ch) = guard(c, bg, 3.0);
                let s = if ch { nc.to_hex() } else { v.clone() };
                fixed.push((k.clone(), s));
                pal_rs.push(r);
            }
        }
    }
    let acc_rgb = get("cursor");
    let (new_acc, _, acc_ch) = guard(acc_rgb, bg, 4.5);
    let acc_str = if acc_ch {
        new_acc.to_hex()
    } else {
        orig("cursor")
    };
    fixed.push(("foreground".to_string(), fg_str.clone()));
    fixed.push(("background".to_string(), orig("background")));
    fixed.push(("cursor".to_string(), acc_str));
    fixed.push(("selection_foreground".to_string(), orig("background")));
    fixed.push(("selection_background".to_string(), fg_str));
    let mut out: Vec<String> = Vec::new();
    for ln in &lines {
        let parts: Vec<&str> = ln.split_whitespace().collect();
        if parts.len() == 2 {
            if let Some((_, v)) = fixed.iter().find(|(k, _)| k == parts[0]) {
                out.push(format!("{} {}", parts[0], v));
                continue;
            }
        }
        out.push(ln.clone());
    }
    let (mn, mx) = if pal_rs.is_empty() {
        (0.0, 0.0)
    } else {
        let mn = pal_rs.iter().cloned().fold(f64::INFINITY, f64::min);
        let mx = pal_rs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        (mn, mx)
    };
    out.push(format!(
        "# 对比度兜底：前景 {fg_r:.1}:1、调色板 {mn:.1}~{mx:.1}:1（只调看不清的色，保色相；深底提亮、浅底压暗）"
    ));
    let mut content = out.join("\n");
    content.push('\n');
    write_atomic(&target_dir()?.join("color-kitty.conf"), &content)
}

/// Fcitx5: ensure the classicui theme names, run the skin generator
/// (`sync-color.sh --install`, reads global-palette.env), then reload.
/// Best effort, like the script.
fn fcitx5(waybar_css: &Path) -> Result<()> {
    let conf = home()?.join(".config/fcitx5/conf/classicui.conf");
    if conf.is_file() {
        if let Ok(text) = std::fs::read_to_string(&conf) {
            let mut out: Vec<String> = Vec::new();
            for ln in text.lines() {
                if ln.starts_with("Theme=") {
                    out.push("Theme=hud-paper".to_string());
                } else if ln.starts_with("DarkTheme=") {
                    out.push("DarkTheme=hud-paper-dark".to_string());
                } else if ln.starts_with("UseDarkTheme=") {
                    out.push("UseDarkTheme=True".to_string());
                } else {
                    out.push(ln.to_string());
                }
            }
            let mut s = out.join("\n");
            s.push('\n');
            let _ = std::fs::write(&conf, s);
        }
    }
    let sync = std::env::var("FCITX_SYNC")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            home()
                .map(|h| h.join(".config/quickshell/scripts/fcitx5/sync-color.sh"))
                .unwrap_or_default()
        });
    if sync.is_file() {
        let _ = Command::new("bash")
            .arg(&sync)
            .arg("--install")
            .env("WAYBAR_CSS", waybar_css)
            .status();
    }
    let _ = Command::new("fcitx5-remote").arg("-r").status();
    Ok(())
}

fn cmd_ok(cmd: &mut Command) -> bool {
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Kitty's remote-control socket(s) in /tmp: the exact `kitty` name, or
/// `kitty-<pid>` when that path was already taken at startup. Plain
/// `kitty @ load-config` cannot find them on its own: `kitty @` locates
/// its instance by opening /dev/tty, which fails outside a terminal.
fn kitty_sockets() -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/tmp") {
        for e in rd.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name == "kitty" || name.starts_with("kitty-") {
                if let Ok(ft) = e.file_type() {
                    if ft.is_socket() {
                        out.push(e.path());
                    }
                }
            }
        }
    }
    out
}

/// Hot reload after all files are written (best effort, like the script):
/// niri config, kitty, mako (only when mako holds the notification bus),
/// waybar (touch style.css, only when waybar is the active bar).
/// The script's `kill -USR1 $(pidof kitty)` is omitted: it signals kitty,
/// not waybar, and waybar already reloads via the style.css touch.
fn reload() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let _ = Command::new("timeout")
        .args(["10", "niri", "msg", "action", "load-config-file"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if cmd_ok(Command::new("pgrep").args(["-x", "kitty"])) {
        // Target each socket explicitly: plain `kitty @ load-config`
        // fails outside a terminal ("open /dev/tty: no such device").
        for sock in kitty_sockets() {
            let addr = format!("unix:{}", sock.display());
            let _ = Command::new("timeout")
                .args(["5", "kitty", "@", "--to", &addr, "load-config"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
    let notif = Command::new("timeout")
        .args(["5", "busctl", "--user", "status", "org.freedesktop.Notifications"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mako_holds =
        notif.contains("mako") || cmd_ok(Command::new("pgrep").args(["-x", "mako"]));
    if mako_holds {
        let _ = Command::new("timeout")
            .args(["5", "makoctl", "reload"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    if cmd_ok(Command::new("pgrep").args(["-x", "waybar"])) {
        if let Ok(style) = home().map(|h| h.join(".config/waybar/style.css")) {
            let _ = Command::new("touch").arg(&style).status();
        }
    }
}

/// Full app distribution for the requested mode.
pub fn distribute_apps(
    tc: &ThemeColors,
    pal: &Palette,
    light: bool,
    avg: Rgb,
    wallpaper: &Path,
) -> Result<()> {
    write_global_palette_env(tc, pal, light)?;
    write_niri(tc, pal, light)?;
    let waybar_css = write_waybar(tc, pal, light)?;
    write_rofi(tc, pal, light)?;
    write_cava(tc, pal, light)?;
    write_mako(tc, pal, light)?;
    write_neovim(tc, pal, light)?;
    write_starship(tc, pal, light)?;
    write_hyprlock(tc, pal, light, wallpaper)?;
    write_kitty(tc, pal, light, avg)?;
    fcitx5(&waybar_css)?;
    reload();
    Ok(())
}

/// The wallpaper path hyprlock should show. `~/.cache/by-mgr/last-wallpaper`
/// is the canonical current wallpaper (theme-sync.sh writes it before
/// calling huehub; palette switches do not change it). Falls back to the
/// `--wallpaper` argument when the record is missing.
pub fn lock_wallpaper(source_wallpaper: Option<&Path>) -> PathBuf {
    if let Ok(home) = home() {
        let rec = home.join(".cache/by-mgr/last-wallpaper");
        if let Ok(text) = std::fs::read_to_string(&rec) {
            let p = PathBuf::from(text.trim());
            if p.is_file() {
                return p;
            }
        }
    }
    source_wallpaper
        .map(|p| p.to_path_buf())
        .unwrap_or_default()
}
