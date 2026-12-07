//! huehub user config: ~/.config/huehub/config.toml
//!
//! Saturation and the default engine are tunable here. A missing file,
//! or a missing key inside it, falls back to the built-in defaults, so
//! existing setups keep working and tuning never needs a rebuild.
//!
//! ```toml
//! engine = "hellwal"  # default engine when no flag/env/file says otherwise
//! [saturation]
//! target = 0.25  # pull muted colors toward this saturation (default 0.35)
//! pull = 0.5     # how far toward target, 0..1 (default 0.7)
//! floor = 0.05   # below this: true grays, left alone (default 0.05)
//! [md3]
//! light_tone = 60  # light-mode accent/muted tone, 0..100 (default 40)
//! [tune.hellwal]  # per-engine fine tuning, applied after extraction
//! saturation = 1.2  # saturation multiplier, default 1.0 (unchanged)
//! hue = 20          # hue shift in degrees, default 0 (unchanged)
//! brightness = 1.0  # lightness multiplier, default 1.0 (unchanged)
//! ```
//!
//! A `[tune.<engine>]` section (wallust / hellwal / md3 / static) holds
//! the same three optional keys; a missing section or key means "no
//! change" for that engine. Values are clamped, never fatal: a typo
//! here cannot break the rest of the config or stop huehub from
//! starting.

use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy)]
pub struct SaturationConfig {
    pub target: f64,
    pub pull: f64,
    pub floor: f64,
}

impl Default for SaturationConfig {
    fn default() -> Self {
        SaturationConfig {
            target: 0.35,
            pull: 0.7,
            floor: 0.05,
        }
    }
}

/// Per-engine fine tuning (`[tune.<engine>]` in config.toml), applied
/// in HLS space after extraction: hue shifted by `hue` degrees,
/// saturation multiplied by `saturation`, lightness multiplied by
/// `brightness`. All three default to "no change", so a missing section
/// or key leaves the engine's colors exactly as extracted.
#[derive(Debug, Clone, Copy)]
pub struct Tune {
    pub saturation: f64,
    pub hue: f64,
    pub brightness: f64,
}

impl Default for Tune {
    fn default() -> Self {
        Tune {
            saturation: 1.0,
            hue: 0.0,
            brightness: 1.0,
        }
    }
}

impl Tune {
    /// True when every key is at its "no change" value. Callers use this
    /// as a fast path that returns the color untouched, so an unconfigured
    /// tune is byte-identical to no tune at all (an HLS round-trip could
    /// otherwise drift by 1 LSB).
    pub fn is_identity(&self) -> bool {
        self.saturation == 1.0 && self.hue == 0.0 && self.brightness == 1.0
    }
}

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    saturation: Option<SaturationSection>,
    engine: Option<String>,
    md3: Option<Md3Section>,
    tune: Option<TuneTable>,
}

#[derive(Debug, Default, Deserialize)]
struct TuneTable {
    wallust: Option<TuneSection>,
    hellwal: Option<TuneSection>,
    md3: Option<TuneSection>,
    #[serde(rename = "static")]
    static_: Option<TuneSection>,
}

#[derive(Debug, Default, Deserialize)]
struct TuneSection {
    saturation: Option<toml::Value>,
    hue: Option<toml::Value>,
    brightness: Option<toml::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct SaturationSection {
    target: Option<f64>,
    pull: Option<f64>,
    floor: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct Md3Section {
    light_tone: Option<toml::Value>,
}

fn clamp01(v: f64) -> f64 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

pub fn load_saturation() -> SaturationConfig {
    let mut cfg = SaturationConfig::default();
    let Some(home) = dirs::home_dir() else {
        return cfg;
    };
    let path: PathBuf = home.join(".config/huehub/config.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return cfg;
    };
    let Ok(file) = toml::from_str::<FileConfig>(&text) else {
        eprintln!("huehub: cannot parse {}, using defaults", path.display());
        return cfg;
    };
    if let Some(sec) = file.saturation {
        if let Some(v) = sec.target {
            cfg.target = clamp01(v);
        }
        if let Some(v) = sec.pull {
            cfg.pull = clamp01(v);
        }
        if let Some(v) = sec.floor {
            cfg.floor = clamp01(v);
        }
    }
    cfg
}

/// MD3 light-mode tone for accent/muted (`[md3] light_tone`, 0..100).
/// Default 40 (the MD3 standard); an out-of-range integer is clamped,
/// a non-integer or missing value falls back to 40 without failing, so
/// a typo here never breaks the rest of the config.
pub fn load_md3_light_tone() -> i32 {
    let Some(home) = dirs::home_dir() else {
        return 40;
    };
    let path: PathBuf = home.join(".config/huehub/config.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return 40;
    };
    let Ok(file) = toml::from_str::<FileConfig>(&text) else {
        return 40;
    };
    match file.md3.and_then(|sec| sec.light_tone) {
        Some(toml::Value::Integer(v)) => v.clamp(0, 100) as i32,
        _ => 40,
    }
}

/// A TOML number as f64; anything else (string, bool, table, NaN/inf)
/// is not a number and falls back to the key's default.
fn num(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Integer(i) => Some(*i as f64),
        toml::Value::Float(f) if f.is_finite() => Some(*f),
        _ => None,
    }
}

/// Per-engine fine tuning (`[tune.<engine>]` in config.toml). Missing
/// file/section/key falls back to "no change"; an out-of-range
/// multiplier is clamped (0..5), a hue is wrapped to [0, 360), and a
/// non-number value is ignored — so a typo here never breaks the rest
/// of the config or stops huehub from starting.
pub fn load_tune(engine: crate::backends::Engine) -> Tune {
    let mut tune = Tune::default();
    let Some(home) = dirs::home_dir() else {
        return tune;
    };
    let path: PathBuf = home.join(".config/huehub/config.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return tune;
    };
    let Ok(file) = toml::from_str::<FileConfig>(&text) else {
        return tune;
    };
    let sec = match file.tune {
        Some(t) => match engine {
            crate::backends::Engine::Wallust => t.wallust,
            crate::backends::Engine::Hellwal => t.hellwal,
            crate::backends::Engine::Md3 => t.md3,
            crate::backends::Engine::Static => t.static_,
        },
        None => None,
    };
    let Some(sec) = sec else {
        return tune;
    };
    if let Some(v) = sec.saturation.and_then(|v| num(&v)) {
        tune.saturation = if v.is_nan() { 1.0 } else { v.clamp(0.0, 5.0) };
    }
    if let Some(v) = sec.hue.and_then(|v| num(&v)) {
        tune.hue = ((v % 360.0) + 360.0) % 360.0;
    }
    if let Some(v) = sec.brightness.and_then(|v| num(&v)) {
        tune.brightness = if v.is_nan() { 1.0 } else { v.clamp(0.0, 5.0) };
    }
    tune
}

/// Default engine from ~/.config/huehub/config.toml (`engine = "hellwal"`).
/// Returns Ok(None) when the file/key is missing, so the caller falls back
/// to the next default; a present but invalid value ("off" or unknown)
/// is an error, matching `--engine` / `THEME_ENGINE` behaviour.
pub fn load_engine() -> anyhow::Result<Option<crate::backends::Engine>> {
    let Some(home) = dirs::home_dir() else {
        return Ok(None);
    };
    let path: PathBuf = home.join(".config/huehub/config.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(None);
    };
    let Ok(file) = toml::from_str::<FileConfig>(&text) else {
        return Ok(None);
    };
    let Some(raw) = file.engine else {
        return Ok(None);
    };
    Ok(Some(crate::backends::Engine::parse(&raw)?))
}
