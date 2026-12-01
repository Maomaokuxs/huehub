mod backends;
mod color;
mod distribute;
mod gtk;
mod roles;
mod scheme_file;
mod sha1;
mod theme;

use anyhow::{Context, Result};
use backends::Engine;
use clap::{Args, Parser, Subcommand};
use color::Rgb;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "huehub",
    version,
    about = "Color distribution hub: palettes from wallust / hellwal / static files, distributed to KDE Plasma color schemes and GTK (hud-breeze) colors"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
#[group(required = true, multiple = false, id = "mode")]
struct Mode {
    /// Daytime: light palette, day derivation
    #[arg(long)]
    light: bool,
    /// Nighttime: dark palette, night derivation
    #[arg(long)]
    dark: bool,
}

#[derive(Args)]
struct Source {
    /// Wallpaper image (wallust / hellwal engines)
    #[arg(long)]
    wallpaper: Option<PathBuf>,
    /// Extractor engine: wallust | hellwal | static.
    /// Overrides THEME_ENGINE and ~/.config/by-mgr/theme-engine.
    #[arg(long)]
    engine: Option<String>,
    /// Palette JSON file (static engine; implies --engine static)
    #[arg(long)]
    palette: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Print the palette and the derived theme colors (no writes)
    Palette {
        #[command(flatten)]
        source: Source,
        #[command(flatten)]
        mode: Mode,
        /// Print only the raw palette JSON (wallust/hellwal shape),
        /// for theme-sync.sh; nothing else is printed
        #[arg(long)]
        json: bool,
    },
    /// Generate the schemes and apply the requested one
    Apply {
        #[command(flatten)]
        source: Source,
        #[command(flatten)]
        mode: Mode,
        /// Print the .colors files instead of writing/applying them
        #[arg(long)]
        dry_run: bool,
        /// Use this palette JSON file for the requested mode instead of
        /// extracting it (theme-sync.sh passes the palette it already
        /// extracted, so each mode is computed exactly once). The other
        /// mode is still extracted. An unreadable/invalid file falls
        /// back to extraction.
        #[arg(long)]
        mode_palette: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Palette {
            source,
            mode,
            json,
        } => {
            let engine = resolve_source_engine(&source)?;
            validate(engine, &source)?;
            if json {
                cmd_palette_json(&source, engine, mode.light)
            } else {
                cmd_palette(&source, engine, mode.light)
            }
        }
        Command::Apply {
            source,
            mode,
            dry_run,
            mode_palette,
        } => {
            let engine = resolve_source_engine(&source)?;
            validate(engine, &source)?;
            cmd_apply(&source, engine, mode.light, dry_run, mode_palette.as_deref())
        }
    }
}

/// A palette file on the command line implies the static engine,
/// unless --engine explicitly says otherwise.
fn resolve_source_engine(source: &Source) -> Result<Engine> {
    if source.engine.is_none() && source.palette.is_some() {
        return Ok(Engine::Static);
    }
    backends::resolve_engine(source.engine.as_deref())
}

fn validate(engine: Engine, source: &Source) -> Result<()> {
    match engine {
        Engine::Static => {
            anyhow::ensure!(source.palette.is_some(), "static engine needs --palette <file>");
        }
        _ => {
            anyhow::ensure!(
                source.wallpaper.is_some(),
                "{} engine needs --wallpaper <image>",
                engine.name()
            );
        }
    }
    Ok(())
}

/// The day derivation needs the image mean color (theme-sync.sh's
/// AVGHEX). When the palette actually came from a static file there is
/// no wallpaper: the palette's background is the anchor the day theme
/// is built from.
fn average_for(engine: Engine, image: Option<&Path>, pal: &theme::Palette) -> Result<Rgb> {
    match engine {
        Engine::Static => Ok(pal.background),
        _ => theme::average_color(image.context("no wallpaper for average color")?),
    }
}

fn print_palette(source: &Path, pal: &theme::Palette, avg: Rgb, light: bool) -> Result<theme::ThemeColors> {
    let tc = if light {
        theme::derive_day(pal, avg)
    } else {
        theme::derive_night(pal)
    };
    println!("source: {}", source.display());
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

fn cmd_palette(source: &Source, engine: Engine, light: bool) -> Result<()> {
    let (pal, actual) = backends::load_palette(
        engine,
        source.wallpaper.as_deref(),
        source.palette.as_deref(),
        light,
    )?;
    let avg = average_for(actual, source.wallpaper.as_deref(), &pal)?;
    let shown = source
        .wallpaper
        .as_deref()
        .or(source.palette.as_deref())
        .context("no source path to show")?;
    let tc = print_palette(shown, &pal, avg, light)?;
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

fn cmd_palette_json(source: &Source, engine: Engine, light: bool) -> Result<()> {
    let (pal, _) = backends::load_palette(
        engine,
        source.wallpaper.as_deref(),
        source.palette.as_deref(),
        light,
    )?;
    println!("{}", backends::palette_json(&pal));
    Ok(())
}

/// The requested mode's palette: the file theme-sync.sh hands over
/// when it already extracted it, otherwise a fresh extraction.
/// Returns the palette and the engine that (would have) produced it.
fn mode_palette_or_extract(
    source: &Source,
    engine: Engine,
    mode_file: Option<&Path>,
    light: bool,
) -> Result<(theme::Palette, Engine)> {
    if let Some(f) = mode_file {
        if let Ok(text) = std::fs::read_to_string(f) {
            if let Ok(pal) = backends::parse_palette_json(&text) {
                return Ok((pal, engine));
            }
        }
        eprintln!(
            "huehub: --mode-palette {} unreadable, extracting instead",
            f.display()
        );
    }
    backends::load_palette(
        engine,
        source.wallpaper.as_deref(),
        source.palette.as_deref(),
        light,
    )
}

fn cmd_apply(
    source: &Source,
    engine: Engine,
    light: bool,
    dry_run: bool,
    mode_palette: Option<&Path>,
) -> Result<()> {
    // Both schemes are always generated (light palette -> day theme,
    // dark palette -> night theme); the requested one is applied.
    //
    // Every backend runs as its own process (the wallust/hellwal CLIs,
    // or a plain file read for static), so the wallust CAM16-view bug
    // that forced the old child-process workaround cannot happen here:
    // one CLI invocation computes exactly one palette.
    let (day_pal, day_engine) = if light {
        mode_palette_or_extract(source, engine, mode_palette, true)?
    } else {
        backends::load_palette(
            engine,
            source.wallpaper.as_deref(),
            source.palette.as_deref(),
            true,
        )?
    };
    let (night_pal, _) = if !light {
        mode_palette_or_extract(source, engine, mode_palette, false)?
    } else {
        backends::load_palette(
            engine,
            source.wallpaper.as_deref(),
            source.palette.as_deref(),
            false,
        )?
    };
    let avg = average_for(day_engine, source.wallpaper.as_deref(), &day_pal)?;
    let day = theme::derive_day(&day_pal, avg);
    let night = theme::derive_night(&night_pal);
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
    // GTK (hud-breeze) is distributed before the KDE scheme is applied,
    // so a GTK failure stops the apply instead of leaving a new KDE
    // scheme active with stale GTK colors.
    let requested = if light { &day } else { &night };
    gtk::distribute_gtk(requested, light)?;
    distribute::apply_scheme(&dir, light)?;
    let applied = if light {
        &written.light_path
    } else {
        &written.dark_path
    };
    let hash = distribute::write_scheme_hash(applied)?;
    distribute::notify(
        "huehub",
        &format!("Applied {} (hash {})", applied.display(), hash),
    );
    println!("applied {} hash={hash}", applied.display());
    Ok(())
}
