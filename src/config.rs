//! huehub user config: ~/.config/huehub/config.toml
//!
//! Only saturation is tunable for now. A missing file, or a missing key
//! inside it, falls back to the built-in defaults, so existing setups
//! keep working and tuning never needs a rebuild.
//!
//! ```toml
//! [saturation]
//! target = 0.25  # pull muted colors toward this saturation (default 0.35)
//! pull = 0.5     # how far toward target, 0..1 (default 0.7)
//! floor = 0.05   # below this: true grays, left alone (default 0.05)
//! ```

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

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    saturation: Option<SaturationSection>,
}

#[derive(Debug, Default, Deserialize)]
struct SaturationSection {
    target: Option<f64>,
    pull: Option<f64>,
    floor: Option<f64>,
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
