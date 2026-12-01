# wallust-kde

KDE Plasma color schemes generated from a wallust palette — with the
distribution logic written from scratch in Rust.

## What it does

1. **Extract** — uses wallust as a library (`wallust = "3.5"`) to generate
   the 16-color palette plus background/foreground from a wallpaper, using
   the user's own `~/.config/wallust/wallust.toml` (same backend,
   colorspace and contrast settings as the `wallust` CLI).
2. **Derive** — computes the theme colors (BG/FG/ACCENT/MUTED) with the same
   formulas `theme-sync.sh` uses, then maps the palette onto the roles a
   KDE color scheme needs. Roles that have a direct wallust counterpart use
   that color verbatim; the rest are deterministic mixes of the theme
   colors. There is no Monet/HCT remapping step: the KDE colors *are* the
   wallust colors.
3. **Distribute** — writes `MaterialYouLight`/`MaterialYouDark` `.colors`
   files (plus the `2.colors` copies and the darker-titlebar variants),
   applies the requested scheme with `plasma-apply-colorscheme`, and writes
   the SHA-1 of the applied file to `kdeglobals` as `ColorSchemeHash`.

Note: `apply` generates the light and dark palettes in two separate
child processes (itself, `palette --raw`). wallust's salience colorspace
keeps a process-global CAM16 view (`CAM16_VIEW: OnceLock`) that is set
from the first palette generation in a process and silently ignored
afterwards; Light16 and Dark16 need different views, so generating both
in one process poisons the second palette. A child process generates
exactly one palette, so its view is always right.

## Usage

```
wallust-kde palette --wallpaper <image> --light|--dark   # print palette + derived colors + roles
wallust-kde apply --wallpaper <image> --light|--dark     # generate + apply
wallust-kde apply --wallpaper <image> --light --dry-run  # print the .colors files
```

## License

GPL-3.0. The distribution logic here is a from-scratch reimplementation;
it does not contain code from kde-material-you-colors (GPL-3.0, by
luisbocanegra), which was only used as a behavioral reference for the
`.colors` file format. wallust itself is MIT.
