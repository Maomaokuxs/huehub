mod backends;
mod color;
mod config;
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
    about = "Color palette extractor: palettes from wallust / hellwal / md3 / static files, printed as JSON (distribution lives in theme-sync.sh)"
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
    /// Wallpaper image (wallust / hellwal / md3 engines)
    #[arg(long)]
    wallpaper: Option<PathBuf>,
    /// Extractor engine: wallust | hellwal | md3 | static.
    /// Overrides THEME_ENGINE and config.toml `engine`.
    #[arg(long)]
    engine: Option<String>,
    /// Palette JSON file (static engine; implies --engine static)
    #[arg(long)]
    palette: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Four colors from the image itself: split it into 2x2 quadrants
    /// and print the mean color of each (top-left, top-right,
    /// bottom-left, bottom-right). No palette engine involved.
    Quadrant {
        /// Wallpaper image to sample
        #[arg(long)]
        wallpaper: PathBuf,
    },
    /// Four palettes from one image: each quadrant is treated as its own
    /// image and run through the engine (16 colors each), so the script
    /// can pick theme colors from all four regions instead of one
    /// whole-image palette.
    QuadrantPalette {
        /// Wallpaper image to sample
        #[arg(long)]
        wallpaper: PathBuf,
        /// Extractor engine: wallust | hellwal | md3.
        /// Overrides THEME_ENGINE and config.toml `engine`.
        #[arg(long)]
        engine: Option<String>,
        /// Daytime: light palette, day derivation
        #[arg(long)]
        light: bool,
        /// Nighttime: dark palette, night derivation
        #[arg(long)]
        dark: bool,
    },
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
        /// Print the derived theme colors as JSON
        /// {"bg","fg","accent","muted"} (theme-sync.sh --preview)
        #[arg(long)]
        theme_json: bool,
        /// Derive bg/fg/accent/muted from the four quadrant palettes
        /// (each quadrant run through the engine like its own image),
        /// using the same picking rules as the single-palette derivation.
        /// The 16 colors still come from the whole-wallpaper palette.
        #[arg(long)]
        quadrant_theme: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::QuadrantPalette {
            wallpaper,
            engine,
            light,
            dark,
        } => {
            let eng = crate::backends::resolve_engine(engine.as_deref())?;
            let cfg = crate::config::load_saturation();
            let pals = crate::backends::quadrant_palettes(eng, &wallpaper, light || !dark, &cfg)?;
            let names = ["top_left", "top_right", "bottom_left", "bottom_right"];
            let mut obj = serde_json::Map::new();
            for (i, name) in names.iter().enumerate() {
                let p = &pals[i];
                let mut colors = serde_json::Map::new();
                for (j, c) in p.colors.iter().enumerate() {
                    colors.insert(format!("color{j}"), serde_json::Value::String(c.to_hex()));
                }
                obj.insert(
                    name.to_string(),
                    serde_json::json!({
                        "colors": colors,
                        "special": {
                            "background": p.background.to_hex(),
                            "foreground": p.foreground.to_hex(),
                            "cursor": p.cursor.to_hex(),
                        },
                    }),
                );
            }
            println!("{}", serde_json::Value::Object(obj));
            Ok(())
        }
        Command::Quadrant { wallpaper } => {
            let qs = crate::theme::quadrant_colors(&wallpaper)?;
            let hex: Vec<String> = qs.iter().map(|c| c.to_hex()).collect();
            println!(
                "{}",
                serde_json::json!({
                    "quadrants": hex,
                    "top_left": hex[0],
                    "top_right": hex[1],
                    "bottom_left": hex[2],
                    "bottom_right": hex[3],
                })
            );
            Ok(())
        }
        Command::Palette {
            source,
            mode,
            json,
            theme_json,
            quadrant_theme,
        } => {
            let resolved = resolve_palette_source(&source)?;
            if json {
                cmd_palette_json(&resolved, mode.light)
            } else {
                cmd_palette(&resolved, mode.light, theme_json, quadrant_theme)
            }
        }
    }
}

/// Where the palette comes from: extracted through an engine, or read
/// verbatim from a palette JSON file (selection contract).
enum PaletteSource {
    Extract {
        engine: Engine,
        wallpaper: Option<PathBuf>,
        palette_file: Option<PathBuf>,
    },
    File(PathBuf),
}

/// A palette file on the command line implies the static engine,
/// unless --engine explicitly says otherwise.
fn resolve_source_engine(source: &Source) -> Result<Engine> {
    if source.engine.is_none() && source.palette.is_some() {
        return Ok(Engine::Static);
    }
    backends::resolve_engine(source.engine.as_deref())
}

/// Palette selection contract (quickshell color center): when the caller
/// passes no explicit source flags, huehub reads the selection files
/// itself, so theme-sync.sh and the color center get the same behavior.
/// - `~/.config/by-mgr/palette-mode` = "default": static engine with
///   `~/.config/by-mgr/default-palette.json`.
/// - otherwise + `~/.cache/by-mgr/selected-palette.json` present: that
///   file is the palette for the requested mode.
/// Explicit `--wallpaper` / `--palette` / `--engine` always win: an
/// explicit source is extracted exactly as before.
fn resolve_palette_source(source: &Source) -> Result<PaletteSource> {
    let engine = resolve_source_engine(source)?;
    if source.wallpaper.is_some() || source.palette.is_some() || source.engine.is_some() {
        return Ok(PaletteSource::Extract {
            engine,
            wallpaper: source.wallpaper.clone(),
            palette_file: source.palette.clone(),
        });
    }
    let extract = || PaletteSource::Extract {
        engine,
        wallpaper: None,
        palette_file: None,
    };
    let Some(home) = dirs::home_dir() else {
        return Ok(extract());
    };
    let mode = std::fs::read_to_string(home.join(".config/by-mgr/palette-mode"))
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    if mode == "default" {
        let def = home.join(".config/by-mgr/default-palette.json");
        if def.is_file() {
            return Ok(PaletteSource::File(def));
        }
        eprintln!(
            "huehub: palette-mode is default but default-palette.json is missing; extracting instead"
        );
    }
    let sel = home.join(".cache/by-mgr/selected-palette.json");
    if sel.is_file() {
        if let Ok(meta) = std::fs::metadata(&sel) {
            if meta.len() > 0 {
                return Ok(PaletteSource::File(sel));
            }
        }
    }
    Ok(extract())
}

fn load_resolved(
    resolved: &PaletteSource,
    light: bool,
    cfg: &config::SaturationConfig,
) -> Result<(theme::Palette, Engine, Option<theme::ThemeColors>)> {
    match resolved {
        PaletteSource::File(f) => {
            let text = std::fs::read_to_string(f)
                .with_context(|| format!("cannot read palette file {}", f.display()))?;
            // A selected/default palette is the static engine's output,
            // so [tune.static] applies to it exactly like a --palette
            // file through load_palette. Unconfigured: identity, verbatim.
            let mut pal = backends::parse_palette_json(&text)?;
            pal.tune(&config::load_tune(Engine::Static));
            Ok((pal, Engine::Static, None))
        }
        PaletteSource::Extract {
            engine,
            wallpaper,
            palette_file,
        } => {
            match engine {
                Engine::Static => {
                    anyhow::ensure!(
                        palette_file.is_some(),
                        "static engine needs --palette <file>"
                    );
                }
                _ => {
                    anyhow::ensure!(
                        wallpaper.is_some(),
                        "{} engine needs --wallpaper <image>",
                        engine.name()
                    );
                }
            }
            backends::load_palette(
                *engine,
                wallpaper.as_deref(),
                palette_file.as_deref(),
                light,
                cfg,
            )
        }
    }
}

/// The day derivation needs the image mean color (theme-sync.sh's
/// AVGHEX). When the caller passes an explicit wallpaper, its mean is
/// used even for a static/selected palette: the palette file overrides
/// the palette, not the mean (old apply did the same — its
/// mode_palette_or_extract returned the configured engine, and
/// source.wallpaper was always passed, so avg was always the wallpaper
/// mean). Only when no wallpaper is given does a static palette fall
/// back to its own background as the anchor (the default-palette case,
/// where theme-sync.sh passes no --wallpaper).
fn average_for(engine: Engine, image: Option<&Path>, pal: &theme::Palette) -> Result<Rgb> {
    if let Some(img) = image {
        return theme::average_color(img);
    }
    match engine {
        Engine::Static => Ok(pal.background),
        _ => anyhow::bail!("no wallpaper for average color"),
    }
}

fn print_palette(
    source: &Path,
    pal: &theme::Palette,
    avg: Rgb,
    light: bool,
    tc: &theme::ThemeColors,
) {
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
}

fn cmd_palette(
    resolved: &PaletteSource,
    light: bool,
    theme_json: bool,
    quadrant_theme: bool,
) -> Result<()> {
    let sat_cfg = config::load_saturation();
    let (pal, actual, md3_theme) = load_resolved(resolved, light, &sat_cfg)?;
    let wallpaper = match resolved {
        PaletteSource::Extract { wallpaper, .. } => wallpaper.as_deref(),
        PaletteSource::File(_) => None,
    };
    let avg = average_for(actual, wallpaper, &pal)?;
    // The day derivation's bg/fg come from the image mean, not the
    // palette — the mean gets the same tune, or a tuned light theme
    // would be half-tuned (accent shifted, bg/fg still at the old hue).
    // Unconfigured: identity, the mean is untouched.
    let avg = avg.tune(&config::load_tune(actual));
    // Theme colors: md3 comes straight from the MD3 scheme (bg=surface,
    // fg=on_surface, accent/muted at [md3] light_tone), not the
    // wallust/hellwal derivation. --quadrant-theme is the exception: it
    // goes through the quadrant derivation for every engine — the picking
    // rules run on the same 16-color shape md3 produces, so an md3
    // quadrant theme picks across the four MD3 palettes instead of
    // using the scheme directly.
    let tc = if quadrant_theme {
        let wp = wallpaper.context(
            "--quadrant-theme needs --wallpaper (the four quadrants are cut from it)",
        )?;
        let eng = match resolved {
            PaletteSource::Extract { engine, .. } => *engine,
            PaletteSource::File(_) => anyhow::bail!(
                "--quadrant-theme needs an engine (wallust/hellwal/md3), not a palette file"
            ),
        };
        let pals = backends::quadrant_palettes(eng, wp, light, &sat_cfg)?;
        if light {
            theme::derive_day_from_quadrants(&pals, avg, &sat_cfg)
        } else {
            theme::derive_night_from_quadrants(&pals, &sat_cfg)
        }
    } else if let Some(t) = md3_theme {
        t
    } else if light {
        theme::derive_day(&pal, avg, &sat_cfg)
    } else {
        theme::derive_night(&pal, &sat_cfg)
    };
    if theme_json {
        println!(
            "{{\"bg\":\"{}\",\"fg\":\"{}\",\"accent\":\"{}\",\"muted\":\"{}\"}}",
            tc.bg.to_hex(),
            tc.fg.to_hex(),
            tc.accent.to_hex(),
            tc.muted.to_hex()
        );
        return Ok(());
    }
    let shown = match resolved {
        PaletteSource::Extract {
            wallpaper,
            palette_file,
            ..
        } => wallpaper.as_deref().or(palette_file.as_deref()),
        PaletteSource::File(f) => Some(f.as_path()),
    }
    .context("no source path to show")?;
    print_palette(shown, &pal, avg, light, &tc);
    Ok(())
}

fn cmd_palette_json(resolved: &PaletteSource, light: bool) -> Result<()> {
    let sat_cfg = config::load_saturation();
    let (pal, _, _) = load_resolved(resolved, light, &sat_cfg)?;
    println!("{}", backends::palette_json(&pal));
    Ok(())
}
