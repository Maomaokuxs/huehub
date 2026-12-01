//! Pluggable color-extraction backends. Every backend is an external
//! command (or a plain file, for `static`) and returns the same [`Palette`]
//! shape: the wallust/hellwal JSON shape (16 colors + background /
//! foreground / cursor). The hub core only distributes; it never cares
//! where the palette came from.
//!
//! Engine selection (same order as theme-sync.sh): explicit `--engine` >
//! `THEME_ENGINE` env > `~/.config/by-mgr/theme-engine` > `wallust`.
//! If the selected engine fails, the next one in the chain is tried
//! (wallust, then hellwal); if none works, the command fails with a clear
//! message instead of applying a stale scheme.
//!
//! Each backend runs as its own process, so the wallust CAM16-view bug
//! (a process-global `OnceLock` that made the second `gen_colors` call in
//! one process silently wrong) cannot happen here: one CLI invocation
//! computes exactly one palette.

use crate::color::Rgb;
use crate::theme::Palette;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Wallust,
    Hellwal,
    Static,
}

impl Engine {
    pub fn name(&self) -> &'static str {
        match self {
            Engine::Wallust => "wallust",
            Engine::Hellwal => "hellwal",
            Engine::Static => "static",
        }
    }

    pub fn parse(s: &str) -> Result<Engine> {
        match s.trim().to_ascii_lowercase().as_str() {
            "wallust" => Ok(Engine::Wallust),
            "hellwal" => Ok(Engine::Hellwal),
            "static" => Ok(Engine::Static),
            "off" => anyhow::bail!(
                "engine is off (~/.config/by-mgr/theme-engine=off); nothing to do"
            ),
            other => anyhow::bail!("unknown engine {other:?} (expected wallust, hellwal or static)"),
        }
    }
}

/// Resolve the engine: explicit flag > THEME_ENGINE env > config file > wallust.
pub fn resolve_engine(flag: Option<&str>) -> Result<Engine> {
    if let Some(f) = flag {
        return Engine::parse(f);
    }
    if let Ok(env) = std::env::var("THEME_ENGINE") {
        if !env.trim().is_empty() {
            return Engine::parse(&env);
        }
    }
    if let Some(home) = dirs::home_dir() {
        let conf = home.join(".config/by-mgr/theme-engine");
        if let Ok(text) = std::fs::read_to_string(&conf) {
            if !text.trim().is_empty() {
                return Engine::parse(&text);
            }
        }
    }
    Ok(Engine::Wallust)
}

/// Parse the wallust/hellwal JSON palette shape:
/// `{"colors": {"color0": "#rrggbb", ...}, "special": {"background",
/// "foreground", "cursor"}}`. All 16 colors plus background and
/// foreground are required; cursor falls back to foreground when absent.
pub fn parse_palette_json(text: &str) -> Result<Palette> {
    let v: serde_json::Value =
        serde_json::from_str(text).context("palette JSON is not valid JSON")?;
    let get = |path: &str| -> Result<Rgb> {
        let mut cur = &v;
        for part in path.split('.') {
            cur = cur
                .get(part)
                .with_context(|| format!("palette JSON is missing {path}"))?;
        }
        let s = cur
            .as_str()
            .with_context(|| format!("palette JSON key {path} is not a string"))?;
        Rgb::from_hex(s)
            .with_context(|| format!("palette JSON key {path} is not a #rrggbb color: {s}"))
    };
    let mut colors = [Rgb::new(0, 0, 0); 16];
    for (i, c) in colors.iter_mut().enumerate() {
        *c = get(&format!("colors.color{i}"))?;
    }
    let cursor = match get("special.cursor") {
        Ok(c) => c,
        Err(_) => get("special.foreground")?,
    };
    Ok(Palette {
        background: get("special.background")?,
        foreground: get("special.foreground")?,
        cursor,
        colors,
    })
}

fn wallust_bin() -> PathBuf {
    // theme-sync.sh resolves the same way: PATH first, then the
    // cargo-installed fallback (kept for machines that still have it).
    if let Ok(out) = Command::new("sh").args(["-c", "command -v wallust"]).output() {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Some(home) = dirs::home_dir() {
        return home.join(".cargo/bin/wallust");
    }
    PathBuf::from("wallust")
}

fn wallust_json_path() -> Result<PathBuf> {
    let cache = dirs::cache_dir().context("no cache dir")?;
    Ok(cache.join("by-mgr/wallust-palette.json"))
}

/// wallust CLI, same invocation theme-sync.sh uses:
/// `wallust run -q -s -b resized -c salience -p light16|dark16 -k -w <img>`.
/// The template in ~/.config/wallust/wallust.toml writes the JSON to
/// ~/.cache/by-mgr/wallust-palette.json.
fn wallust_palette(image: &Path, light: bool) -> Result<Palette> {
    let pal = if light { "light16" } else { "dark16" };
    let bin = wallust_bin();
    let json_path = wallust_json_path()?;
    // Drop any stale template output first: wallust does not clear it on
    // failure, and a leftover file from the previous wallpaper would be
    // mistaken for this run's success (theme-sync.sh, 2026-11-29).
    let _ = std::fs::remove_file(&json_path);
    let status = Command::new("timeout")
        .args(["30"])
        .arg(&bin)
        .args([
            "run", "-q", "-s", "-b", "resized", "-c", "salience", "-p", pal, "-k", "-w",
        ])
        .arg(image)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .with_context(|| format!("failed to run {}", bin.display()))?;
    anyhow::ensure!(status.success(), "wallust exited with {status}");
    let text =
        std::fs::read_to_string(&json_path).context("wallust wrote no palette JSON")?;
    anyhow::ensure!(!text.trim().is_empty(), "wallust palette JSON is empty");
    parse_palette_json(&text).context("wallust palette JSON is invalid")
}

fn hellwal_once(image: &Path, light: bool) -> Result<Palette> {
    // --skip-term-colors: never broadcast to the terminal (huehub runs in
    // the background; the broadcast is theme-sync.sh's job on a real
    // wallpaper change, not huehub's).
    // --no-cache: force a fresh computation; the cache key does not
    // distinguish light/dark, so a cached palette could be the wrong mode.
    let mut cmd = Command::new("timeout");
    cmd.args(["30", "hellwal", "-i"]);
    cmd.arg(image);
    cmd.args(["-j", "--skip-term-colors", "--no-cache"]);
    if light {
        cmd.arg("-l");
    } else {
        cmd.arg("-d");
    }
    let out = cmd.output().context("failed to run hellwal")?;
    anyhow::ensure!(out.status.success(), "hellwal exited with {}", out.status);
    let text = String::from_utf8(out.stdout).context("hellwal output is not UTF-8")?;
    parse_palette_json(&text).context("hellwal palette JSON is invalid")
}

/// theme-sync.sh's thumbnail (~/.cache/by-mgr/work-small.png) is only
/// reusable when its id file matches the requested image. The id is
/// `stat -c '%d-%i-%s-%Y'` (device-inode-size-mtime).
fn fresh_thumbnail(image: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let home = dirs::home_dir()?;
    let thumb = home.join(".cache/by-mgr/work-small.png");
    let id_file = home.join(".cache/by-mgr/work-small.id");
    if !thumb.is_file() {
        return None;
    }
    let meta = std::fs::metadata(image).ok()?;
    let want = format!(
        "{}-{}-{}-{}",
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime()
    );
    let have = std::fs::read_to_string(&id_file).ok()?;
    if have.trim() == want {
        Some(thumb)
    } else {
        None
    }
}

fn convert_to_png(src: &Path) -> Result<PathBuf> {
    let dst =
        std::env::temp_dir().join(format!("huehub-ffmpeg-{}.png", std::process::id()));
    let status = Command::new("timeout")
        .args(["30", "ffmpeg", "-y", "-loglevel", "error", "-i"])
        .arg(src)
        .args(["-frames:v", "1"])
        .arg(&dst)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("failed to run ffmpeg")?;
    anyhow::ensure!(status.success() && dst.is_file(), "ffmpeg conversion failed");
    Ok(dst)
}

/// hellwal cannot decode webp/avif, and extensions often lie about the
/// format (theme-sync.sh). Order mirrors the script: the image itself,
/// then the (fresh) thumbnail, then an ffmpeg conversion of the original.
fn hellwal_palette(image: &Path, light: bool) -> Result<Palette> {
    let mut last_err = match hellwal_once(image, light) {
        Ok(p) => return Ok(p),
        Err(e) => e,
    };
    if let Some(thumb) = fresh_thumbnail(image) {
        match hellwal_once(&thumb, light) {
            Ok(p) => return Ok(p),
            Err(e) => last_err = e,
        }
    }
    if let Ok(tmp) = convert_to_png(image) {
        let r = hellwal_once(&tmp, light);
        let _ = std::fs::remove_file(&tmp);
        match r {
            Ok(p) => return Ok(p),
            Err(e) => last_err = e,
        }
    }
    Err(last_err).context("hellwal could not decode the wallpaper")
}

/// Static backend: a hand-designed palette in the same JSON shape, read
/// from a file. This is the "default scheme" input: the palette is used
/// verbatim, no wallpaper involved.
fn static_palette(file: &Path) -> Result<Palette> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("cannot read palette file {}", file.display()))?;
    parse_palette_json(&text).context("palette file is invalid")
}

/// Load one palette through the selected engine, falling back to wallust
/// and then hellwal when the selected engine fails (same direction as
/// theme-sync.sh). Engines that cannot run with the given inputs are
/// skipped. Returns the palette and the engine that actually produced it
/// (matters for the day derivation: only a real wallpaper has a mean
/// color). If none works, the first error is returned.
pub fn load_palette(
    engine: Engine,
    image: Option<&Path>,
    palette_file: Option<&Path>,
    light: bool,
) -> Result<(Palette, Engine)> {
    let mut chain = vec![engine];
    if engine != Engine::Wallust {
        chain.push(Engine::Wallust);
    }
    if engine != Engine::Hellwal {
        chain.push(Engine::Hellwal);
    }
    let mut first_err: Option<anyhow::Error> = None;
    for cand in chain {
        let attempt = match cand {
            Engine::Static => match palette_file {
                Some(f) => static_palette(f),
                None => continue,
            },
            Engine::Wallust => match image {
                Some(img) => wallust_palette(img, light),
                None => continue,
            },
            Engine::Hellwal => match image {
                Some(img) => hellwal_palette(img, light),
                None => continue,
            },
        };
        match attempt {
            Ok(p) => {
                if cand != engine {
                    eprintln!(
                        "huehub: {} failed, fell back to {}",
                        engine.name(),
                        cand.name()
                    );
                }
                return Ok((p, cand));
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => anyhow::bail!("no palette engine could run (give --wallpaper or --palette)"),
    }
}
