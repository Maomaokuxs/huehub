//! Pluggable color-extraction backends. Every backend is an external
//! command (or a plain file, for `static`) and returns the same [`Palette`]
//! shape: the wallust/hellwal JSON shape (16 colors + background /
//! foreground / cursor). The extractor only prints the palette; it never
//! cares where the palette came from.
//!
//! Engine selection (same order as theme-sync.sh): explicit `--engine` >
//! `THEME_ENGINE` env > `~/.config/by-mgr/theme-engine` > `wallust`.
//! If the selected engine fails, the next one in the chain is tried
//! (wallust, then hellwal); if none works, the command fails with a clear
//! message instead of printing a stale palette.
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

/// Resolve the engine: explicit flag > THEME_ENGINE env > by-mgr
/// theme-engine file > huehub config.toml `engine` > wallust.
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
    if let Some(engine) = crate::config::load_engine() {
        return Ok(engine);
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
    for i in 0..16 {
        colors[i] = get(&format!("colors.color{i}"))?;
    }
    let cursor = match get("special.cursor") {
        Ok(v) => v,
        Err(_) => get("special.foreground")?,
    };
    let background = get("special.background")?;
    let foreground = get("special.foreground")?;
    Ok(Palette {
        background,
        foreground,
        cursor,
        colors,
    })
}

fn wallust_bin() -> PathBuf {
    // PATH first, then the RPM-installed fallback (/usr/bin/wallust).
    // The cargo-installed wallust was removed 2026-12-01 (RPM 3.5.2 in use).
    if let Ok(out) = Command::new("sh").args(["-c", "command -v wallust"]).output() {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    PathBuf::from("/usr/bin/wallust")
}

fn wallust_json_path() -> Result<PathBuf> {
    let cache = dirs::cache_dir().context("no cache dir")?;
    Ok(cache.join("by-mgr/wallust-palette.json"))
}

/// Serialize a palette back to the wallust/hellwal JSON shape
/// (`{"colors": {...}, "special": {...}}`): what `palette --json`
/// prints for theme-sync.sh. The `wallpaper` key the template adds
/// is not reproduced; no consumer reads it.
pub fn palette_json(pal: &Palette) -> String {
    let mut colors = serde_json::Map::new();
    for (i, c) in pal.colors.iter().enumerate() {
        colors.insert(format!("color{i}"), serde_json::Value::String(c.to_hex()));
    }
    serde_json::json!({
        "colors": colors,
        "special": {
            "background": pal.background.to_hex(),
            "foreground": pal.foreground.to_hex(),
            "cursor": pal.cursor.to_hex(),
        }
    })
    .to_string()
}

/// A throwaway wallust config dir: a copy of the user's wallust.toml
/// with the template target redirected to a temp file, plus the
/// templates dir. wallust's template output then lands in the temp
/// file instead of the shared ~/.cache/by-mgr/wallust-palette.json,
/// which a later run would overwrite: light and dark runs share the
/// file, so without the sandbox it would end up holding whichever
/// palette ran last.
struct WallustSandbox {
    dir: PathBuf,
    json_path: PathBuf,
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)
        .with_context(|| format!("cannot read {}", src.display()))?
    {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)
                .with_context(|| format!("cannot copy {}", from.display()))?;
        }
    }
    Ok(())
}

fn wallust_sandbox() -> Result<WallustSandbox> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("huehub-wallust-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let config_dir = dirs::config_dir()
        .context("no config dir")?
        .join("wallust");
    let toml = std::fs::read_to_string(config_dir.join("wallust.toml"))
        .context("cannot read ~/.config/wallust/wallust.toml")?;
    let json_path = dir.join("palette.json");
    // The template target in the user's toml: "~/.cache/by-mgr/..." (or
    // the expanded $HOME form). Redirect exactly that one value; if
    // neither spelling is there, fail loudly instead of guessing where
    // the palette JSON goes (guessing wrong would clobber the shared
    // file again).
    let shared_tilde = "~/.cache/by-mgr/wallust-palette.json";
    let shared_abs = wallust_json_path()?;
    let shared_abs = shared_abs.to_string_lossy().into_owned();
    let mut new_toml = toml.clone();
    let mut replaced = false;
    for cand in [shared_tilde, shared_abs.as_str()] {
        if new_toml.contains(cand) {
            new_toml = new_toml.replacen(cand, &json_path.to_string_lossy(), 1);
            replaced = true;
            break;
        }
    }
    anyhow::ensure!(
        replaced,
        "wallust.toml does not point its template at ~/.cache/by-mgr/wallust-palette.json; refusing to guess where the palette JSON goes"
    );
    std::fs::write(dir.join("wallust.toml"), new_toml)?;
    copy_dir(&config_dir.join("templates"), &dir.join("templates"))?;
    Ok(WallustSandbox { dir, json_path })
}

/// wallust CLI, same invocation theme-sync.sh uses:
/// `wallust run -q -s -b resized -c salience -p light16|dark16 -k -w <img>`.
/// The template output goes to a throwaway config dir (see
/// [`wallust_sandbox`]), never to the shared
/// ~/.cache/by-mgr/wallust-palette.json.
fn wallust_palette(image: &Path, light: bool) -> Result<Palette> {
    let pal = if light { "light16" } else { "dark16" };
    let bin = wallust_bin();
    let sandbox = wallust_sandbox()?;
    let status = Command::new("timeout")
        .args(["30"])
        .arg(&bin)
        .arg("-d")
        .arg(&sandbox.dir)
        .args([
            "run", "-q", "-s", "-b", "resized", "-c", "salience", "-p", pal, "-k", "-w",
        ])
        .arg(image)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .with_context(|| format!("failed to run {}", bin.display()))?;
    let result = (|| -> Result<Palette> {
        anyhow::ensure!(status.success(), "wallust exited with {status}");
        let text = std::fs::read_to_string(&sandbox.json_path)
            .context("wallust wrote no palette JSON")?;
        anyhow::ensure!(!text.trim().is_empty(), "wallust palette JSON is empty");
        parse_palette_json(&text).context("wallust palette JSON is invalid")
    })();
    let _ = std::fs::remove_dir_all(&sandbox.dir);
    result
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

/// Four palettes from one image: split it into a 2x2 grid (top-left,
/// top-right, bottom-left, bottom-right) and run the engine on each
/// quadrant as if it were its own image, so every region contributes
/// its own 16 colors instead of one region dominating the whole-image
/// palette. The split is computed from pixel coordinates; each quadrant
/// is written to a throwaway temp file only to feed the external
/// extractor, then deleted — no four image files are left behind.
pub fn quadrant_palettes(
    engine: Engine,
    image: &Path,
    light: bool,
    cfg: &crate::config::SaturationConfig,
) -> Result<[Palette; 4]> {
    use image::GenericImageView;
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
    let hw = w / 2;
    let hh = h / 2;
    let bounds = [
        (0, 0, hw, hh),
        (hw, 0, w, hh),
        (0, hh, hw, h),
        (hw, hh, w, h),
    ];
    let pid = std::process::id();
    let mut out: [Option<Palette>; 4] = [None, None, None, None];
    for (i, (x0, y0, x1, y1)) in bounds.iter().enumerate() {
        let tmp = std::env::temp_dir().join(format!("huehub-quad-{pid}-{i}.png"));
        let crop = image::imageops::crop_imm(&rgb, *x0, *y0, x1 - x0, y1 - y0).to_image();
        crop
            .save(&tmp)
            .with_context(|| format!("cannot write quadrant {i} temp image"))?;
        let pal = (|| -> Result<Palette> {
            let mut p = match engine {
                Engine::Wallust => wallust_palette(&tmp, light)?,
                Engine::Hellwal => hellwal_palette(&tmp, light)?,
                Engine::Static => anyhow::bail!("quadrant palettes need wallust or hellwal, not static"),
            };
            p.boost_saturation(cfg);
            Ok(p)
        })();
        let _ = std::fs::remove_file(&tmp);
        out[i] = Some(pal?);
    }
    Ok([
        out[0].take().unwrap(),
        out[1].take().unwrap(),
        out[2].take().unwrap(),
        out[3].take().unwrap(),
    ])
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
    cfg: &crate::config::SaturationConfig,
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
            Ok(mut p) => {
                if cand != engine {
                    eprintln!(
                        "huehub: {} failed, fell back to {}",
                        engine.name(),
                        cand.name()
                    );
                }
                if cand != Engine::Static {
                    p.boost_saturation(cfg);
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
