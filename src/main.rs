mod color;
mod distribute;
mod roles;
mod scheme_file;
mod sha1;
mod theme;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "wallust-kde",
    version,
    about = "KDE Plasma color schemes from a wallust palette"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
#[group(required = true, multiple = false, id = "mode")]
struct Mode {
    /// Daytime: light16 palette, day derivation
    #[arg(long)]
    light: bool,
    /// Nighttime: dark16 palette, night derivation
    #[arg(long)]
    dark: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Print the wallust palette and the derived theme colors (no writes)
    Palette {
        /// Wallpaper image
        #[arg(long)]
        wallpaper: PathBuf,
        #[command(flatten)]
        mode: Mode,
    },
    /// Generate the schemes and apply the requested one
    Apply {
        /// Wallpaper image
        #[arg(long)]
        wallpaper: PathBuf,
        #[command(flatten)]
        mode: Mode,
        /// Print the .colors files instead of writing/applying them
        #[arg(long)]
        dry_run: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Palette { wallpaper, mode } => cmd_palette(&wallpaper, mode.light),
        Command::Apply {
            wallpaper,
            mode,
            dry_run,
        } => cmd_apply(&wallpaper, mode.light, dry_run),
    }
}

fn print_palette(wallpaper: &Path, light: bool) -> Result<theme::ThemeColors> {
    let pal = theme::load_palette(wallpaper, light)?;
    let avg = theme::average_color(wallpaper)?;
    let tc = if light {
        theme::derive_day(&pal, avg)
    } else {
        theme::derive_night(&pal)
    };
    println!("wallpaper: {}", wallpaper.display());
    println!(
        "mode: {} ({} palette)",
        if light { "light" } else { "dark" },
        if light { "light16" } else { "dark16" }
    );
    println!("average: {}", avg.to_hex());
    println!("background: {}", pal.background.to_hex());
    println!("foreground: {}", pal.foreground.to_hex());
    println!("cursor: {}", pal.cursor.to_hex());
    for (i, c) in pal.colors.iter().enumerate() {
        println!("color{i}: {}", c.to_hex());
    }
    println!("BG: {}", tc.bg.to_hex());
    println!("FG: {}", tc.fg.to_hex());
    println!("ACCENT: {}", tc.accent.to_hex());
    println!("MUTED: {}", tc.muted.to_hex());
    Ok(tc)
}

fn cmd_palette(wallpaper: &Path, light: bool) -> Result<()> {
    let tc = print_palette(wallpaper, light)?;
    let r = roles::roles_for(&tc, light);
    println!("--- roles ---");
    println!("primary: {}", r.primary.to_hex());
    println!("on_primary: {}", r.on_primary.to_hex());
    println!("primary_hover: {}", r.primary_hover.to_hex());
    println!("view_bg: {}", r.view_bg.to_hex());
    println!("window_bg: {}", r.window_bg.to_hex());
    println!("button_bg: {}", r.button_bg.to_hex());
    println!("button_alt_bg: {}", r.button_alt_bg.to_hex());
    println!("on_surface: {}", r.on_surface.to_hex());
    println!("on_surface_variant: {}", r.on_surface_variant.to_hex());
    println!("inactive_fg: {}", r.inactive_fg.to_hex());
    println!("active_fg: {}", r.active_fg.to_hex());
    println!("link: {}", r.link.to_hex());
    Ok(())
}

fn cmd_apply(wallpaper: &Path, light: bool, dry_run: bool) -> Result<()> {
    // Both schemes are always generated (light16 palette -> day theme,
    // dark16 palette -> night theme); the requested one is applied.
    let day = print_palette_quiet(wallpaper, true)?;
    let night = print_palette_quiet(wallpaper, false)?;
    let roles_light = roles::roles_for(&day, true);
    let roles_dark = roles::roles_for(&night, false);
    let light_text = scheme_file::render_scheme(
        "MaterialYouLight",
        "Material You Light",
        &roles_light,
        true,
        false,
    );
    let dark_text = scheme_file::render_scheme(
        "MaterialYouDark",
        "Material You dark",
        &roles_dark,
        false,
        false,
    );
    let light_dt = scheme_file::render_scheme(
        "MaterialYouLight_darker_titlebar",
        "Material You Light (darker titlebar)",
        &roles_light,
        true,
        true,
    );
    let dark_dt = scheme_file::render_scheme(
        "MaterialYouDark_darker_titlebar",
        "Material You dark (darker titlebar)",
        &roles_dark,
        false,
        true,
    );
    if dry_run {
        println!("### MaterialYouLight.colors ###");
        print!("{light_text}");
        println!("### MaterialYouDark.colors ###");
        print!("{dark_text}");
        return Ok(());
    }
    let dir = distribute::color_schemes_dir()?;
    let written = distribute::write_all(&dir, &light_text, &dark_text, &light_dt, &dark_dt)?;
    distribute::apply_scheme(&dir, light)?;
    let applied = if light {
        &written.light_path
    } else {
        &written.dark_path
    };
    let hash = distribute::write_scheme_hash(applied)?;
    distribute::notify(
        "wallust-kde",
        &format!("Applied {} (hash {})", applied.display(), hash),
    );
    println!("applied {} hash={hash}", applied.display());
    Ok(())
}

/// Same as print_palette but without printing (used by `apply`).
fn print_palette_quiet(wallpaper: &Path, light: bool) -> Result<theme::ThemeColors> {
    let pal = theme::load_palette(wallpaper, light)?;
    let avg = theme::average_color(wallpaper)?;
    Ok(if light {
        theme::derive_day(&pal, avg)
    } else {
        theme::derive_night(&pal)
    })
}
