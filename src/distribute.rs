//! Distribution: write the `.colors` files, apply the requested scheme
//! with `plasma-apply-colorscheme`, and record the SHA-1 of the applied
//! file in kdeglobals as `ColorSchemeHash`.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Written {
    pub light_path: PathBuf,
    pub dark_path: PathBuf,
}

pub fn color_schemes_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("no home dir")?;
    Ok(home.join(".local/share/color-schemes"))
}

/// Write all 8 files: Light/Dark, their `2.colors` copies, and the
/// darker-titlebar variants (+ copies). The `2.colors` files are
/// byte-identical to the main files.
pub fn write_all(
    dir: &Path,
    light: &str,
    dark: &str,
    light_darker_titlebar: &str,
    dark_darker_titlebar: &str,
) -> Result<Written> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("MaterialYouLight.colors"), light)?;
    std::fs::write(dir.join("MaterialYouLight2.colors"), light)?;
    std::fs::write(dir.join("MaterialYouDark.colors"), dark)?;
    std::fs::write(dir.join("MaterialYouDark2.colors"), dark)?;
    std::fs::write(
        dir.join("MaterialYouLight_darker_titlebar.colors"),
        light_darker_titlebar,
    )?;
    std::fs::write(
        dir.join("MaterialYouLight_darker_titlebar2.colors"),
        light_darker_titlebar,
    )?;
    std::fs::write(
        dir.join("MaterialYouDark_darker_titlebar.colors"),
        dark_darker_titlebar,
    )?;
    std::fs::write(
        dir.join("MaterialYouDark_darker_titlebar2.colors"),
        dark_darker_titlebar,
    )?;
    Ok(Written {
        light_path: dir.join("MaterialYouLight.colors"),
        dark_path: dir.join("MaterialYouDark.colors"),
    })
}

/// Apply a scheme: the `2.colors` copy first, then the main file.
pub fn apply_scheme(dir: &Path, light: bool) -> Result<()> {
    let (second, first) = if light {
        ("MaterialYouLight2.colors", "MaterialYouLight.colors")
    } else {
        ("MaterialYouDark2.colors", "MaterialYouDark.colors")
    };
    for name in [second, first] {
        // plasma-apply-colorscheme is a Qt GUI app: without a display it
        // cannot load a platform plugin and aborts (SIGABRT). Normally
        // there is a display, so let it use the session display; only
        // force the offscreen platform when no display is present (and
        // no platform override is set), e.g. when run from SSH.
        let mut cmd = Command::new("plasma-apply-colorscheme");
        if std::env::var_os("QT_QPA_PLATFORM").is_none()
            && std::env::var_os("WAYLAND_DISPLAY").is_none()
            && std::env::var_os("DISPLAY").is_none()
        {
            cmd.env("QT_QPA_PLATFORM", "offscreen");
        }
        let status = cmd
            .arg(dir.join(name))
            .status()
            .with_context(|| format!("failed to run plasma-apply-colorscheme on {name}"))?;
        anyhow::ensure!(
            status.success(),
            "plasma-apply-colorscheme {name} failed: {status}"
        );
    }
    Ok(())
}

/// SHA-1 of the applied scheme file, written to kdeglobals as
/// `ColorSchemeHash`. Returns the hash.
pub fn write_scheme_hash(scheme_file: &Path) -> Result<String> {
    let bytes = std::fs::read(scheme_file)?;
    let hash = crate::sha1::sha1_hex(&bytes);
    let status = Command::new("kwriteconfig6")
        .args(["--group", "General", "--key", "ColorSchemeHash", &hash])
        .status()
        .context("failed to run kwriteconfig6")?;
    anyhow::ensure!(status.success(), "kwriteconfig6 failed: {status}");
    Ok(hash)
}

pub fn notify(summary: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["--app-name", "huehub", summary, body])
        .status();
}
