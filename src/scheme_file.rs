//! Render KDE `.colors` scheme files from roles.
//!
//! The section/key layout (including the two comment lines) follows the
//! scheme files this machine already has in
//! `~/.local/share/color-schemes/`; only the values come from our roles.

use crate::color::Rgb;
use crate::roles::Roles;

/// One `[Colors:*]` section: the 12 keys in the order the generated
/// schemes use.
struct Section {
    header: &'static str,
    bg_alt: Rgb,
    bg: Rgb,
    focus: Rgb,
    hover: Rgb,
    fg_active: Rgb,
    fg_inactive: Rgb,
    link: Rgb,
    neg: Rgb,
    neu: Rgb,
    fg_normal: Rgb,
    pos: Rgb,
    vis: Rgb,
}

fn write_section(out: &mut String, s: &Section, hover_comment: bool, normal_comment: bool) {
    out.push_str(s.header);
    out.push('\n');
    out.push_str(&format!("BackgroundAlternate={}\n", s.bg_alt.to_hex()));
    out.push_str(&format!("BackgroundNormal={}\n", s.bg.to_hex()));
    out.push_str(&format!("DecorationFocus={}\n", s.focus.to_hex()));
    if hover_comment {
        out.push_str("#-----------------------------------------------\n");
    }
    out.push_str(&format!("DecorationHover={}\n", s.hover.to_hex()));
    out.push_str(&format!("ForegroundActive={}\n", s.fg_active.to_hex()));
    out.push_str(&format!("ForegroundInactive={}\n", s.fg_inactive.to_hex()));
    out.push_str(&format!("ForegroundLink={}\n", s.link.to_hex()));
    out.push_str(&format!("ForegroundNegative={}\n", s.neg.to_hex()));
    out.push_str(&format!("ForegroundNeutral={}\n", s.neu.to_hex()));
    if normal_comment {
        out.push_str("#--- Window titles, context icons\n");
    }
    out.push_str(&format!("ForegroundNormal={}\n", s.fg_normal.to_hex()));
    out.push_str(&format!("ForegroundPositive={}\n", s.pos.to_hex()));
    out.push_str(&format!("ForegroundVisited={}\n", s.vis.to_hex()));
    out.push('\n');
}

/// Render one scheme file. `scheme_id` is the `ColorScheme` value
/// (e.g. `MaterialYouLight`); `name` is the display name.
pub fn render_scheme(
    scheme_id: &str,
    name: &str,
    roles: &Roles,
    light: bool,
    darker_titlebar: bool,
) -> String {
    let r = roles;
    // The darker-titlebar variant uses the View background for headers.
    let header_bg = if darker_titlebar {
        r.view_bg
    } else {
        r.window_bg
    };
    let mut out = String::new();

    out.push_str("[ColorEffects:Disabled]\n");
    out.push_str(&format!("Color={}\n", r.window_bg.to_hex()));
    out.push_str(
        "ColorAmount=0.5\nColorEffect=3\nContrastAmount=0\nContrastEffect=0\nIntensityAmount=0\nIntensityEffect=0\n\n",
    );

    out.push_str("[ColorEffects:Inactive]\n");
    out.push_str("ChangeSelectionColor=true\n");
    out.push_str(&format!(
        "Color={}\n",
        if light { "#ffffff" } else { "#000000" }
    ));
    out.push_str(
        "ColorAmount=0.025\nColorEffect=0\nContrastAmount=0.1\nContrastEffect=0\n",
    );
    out.push_str(&format!(
        "Enable={}\n",
        if light { "false" } else { "true" }
    ));
    out.push_str("IntensityAmount=0\nIntensityEffect=0\n\n");

    // The 12-key sections, in file order.
    let sec = |header: &'static str,
               bg_alt: Rgb,
               bg: Rgb,
               focus: Rgb,
               hover: Rgb,
               fg_active: Rgb,
               fg_inactive: Rgb,
               link: Rgb,
               fg_normal: Rgb| {
        Section {
            header,
            bg_alt,
            bg,
            focus,
            hover,
            fg_active,
            fg_inactive,
            link,
            neg: r.neg,
            neu: r.neu,
            fg_normal,
            pos: r.pos,
            vis: r.vis,
        }
    };
    write_section(
        &mut out,
        &sec(
            "[Colors:Button]",
            r.button_alt_bg,
            r.button_bg,
            r.primary,
            r.primary,
            r.on_surface,
            r.inactive_fg,
            r.link,
            r.on_surface,
        ),
        false,
        false,
    );
    write_section(
        &mut out,
        &sec(
            "[Colors:Complementary]",
            r.view_bg,
            r.window_bg,
            r.primary,
            r.primary,
            r.active_fg,
            r.inactive_fg,
            r.link,
            r.on_surface_variant,
        ),
        false,
        false,
    );
    write_section(
        &mut out,
        &sec(
            "[Colors:Header]",
            r.window_bg,
            header_bg,
            r.primary,
            r.primary,
            r.active_fg,
            r.inactive_fg,
            r.link,
            r.on_surface_variant,
        ),
        false,
        false,
    );
    write_section(
        &mut out,
        &sec(
            "[Colors:Header][Inactive]",
            r.window_bg,
            header_bg,
            r.primary,
            r.primary,
            r.active_fg,
            r.inactive_fg,
            r.link,
            r.on_surface_variant,
        ),
        false,
        false,
    );
    write_section(
        &mut out,
        &Section {
            header: "[Colors:Selection]",
            bg_alt: r.primary,
            bg: r.primary,
            focus: r.primary,
            hover: r.primary_hover,
            fg_active: r.on_primary,
            fg_inactive: r.on_primary,
            link: r.sel_link,
            neg: r.sel_neg,
            neu: r.sel_neu,
            fg_normal: r.on_primary,
            pos: r.sel_pos,
            vis: r.sel_vis,
        },
        false,
        false,
    );
    write_section(
        &mut out,
        &sec(
            "[Colors:Tooltip]",
            r.button_alt_bg,
            r.window_bg,
            r.primary,
            r.primary,
            r.on_surface,
            r.inactive_fg,
            r.link,
            r.on_surface,
        ),
        false,
        false,
    );
    write_section(
        &mut out,
        &sec(
            "[Colors:View]",
            r.window_bg,
            r.view_bg,
            r.primary,
            r.primary_hover,
            r.active_fg,
            r.inactive_fg,
            r.link,
            r.on_surface,
        ),
        true,
        false,
    );
    write_section(
        &mut out,
        &sec(
            "[Colors:Window]",
            r.button_alt_bg,
            r.window_bg,
            r.primary,
            r.primary,
            r.link,
            r.inactive_fg,
            r.link,
            r.on_surface_variant,
        ),
        false,
        true,
    );

    out.push_str("[General]\n");
    out.push_str(&format!("ColorScheme={scheme_id}\n"));
    out.push_str(&format!("Name={name}\n"));
    out.push_str("shadeSortColumn=true\n\n");

    out.push_str("[KDE]\ncontrast=4\nframeContrast=0.2\n\n");

    out.push_str("[WM]\n");
    out.push_str(&format!(
        "activeBackground={}\n",
        r.button_alt_bg.to_argb_hex()
    ));
    out.push_str(&format!("activeBlend={}\n", r.button_alt_bg.to_csv()));
    out.push_str(&format!(
        "activeForeground={}\n",
        r.on_surface.to_hex()
    ));
    out.push_str(&format!(
        "inactiveBackground={}\n",
        r.primary_hover.to_argb_hex()
    ));
    out.push_str(&format!(
        "inactiveBlend={}\n",
        r.primary_hover.to_csv()
    ));
    out.push_str(&format!(
        "inactiveForeground={}\n",
        r.on_surface_variant.to_hex()
    ));
    out.push('\n');
    out
}
