# huehub

A color palette extractor: it takes a palette from one of several
extractor backends and prints it as JSON (plus the derived theme
colors). huehub only extracts — distribution to KDE/GTK/apps lives in
theme-sync.sh.

## What it does

1. **Extract** — pluggable backends, all external commands, each
   returning the same palette shape (16 colors + background /
   foreground / cursor, the wallust/hellwal JSON shape):
   - **wallust** (default): `wallust run -q -s -b resized -c salience
     -p light16|dark16 -k -w <image>`, JSON via the user's own
     `~/.config/wallust/wallust.toml` template
     (`~/.cache/by-mgr/wallust-palette.json`).
   - **hellwal**: `hellwal -i <image> -j --skip-term-colors --no-cache
     -l|-d`. hellwal cannot decode webp/avif, so on failure it retries
     with theme-sync.sh's thumbnail (`~/.cache/by-mgr/work-small.png`,
     only when its id file proves it is the same image) and then with
     an ffmpeg conversion of the original.
   - **static**: a hand-designed palette JSON file in the same shape.
     This is the "default scheme" input: the palette is used verbatim,
     no wallpaper involved; the day derivation uses the palette's
     background as its anchor color.

   Engine selection: `--engine` > `THEME_ENGINE` env >
   `~/.config/by-mgr/theme-engine` > `wallust`. If the selected engine
   fails, the next one in the chain is tried (wallust, then hellwal);
   if none works, the command fails with a clear message instead of
   printing a stale palette.

   Each backend runs as its own process, so the wallust CAM16-view bug
   (a process-global `OnceLock` that made the second `gen_colors` call
   in one process silently wrong) cannot happen here: one CLI
   invocation computes exactly one palette.
2. **Derive** — computes the theme colors (BG/FG/ACCENT/MUTED) with the
   same formulas `theme-sync.sh` uses. There is no Monet/HCT remapping
   step: the derived colors come straight from the palette.

   Palette selection contract (quickshell color center): with no
   explicit `--wallpaper` / `--palette` / `--engine`, huehub reads the
   selection files itself — `~/.config/by-mgr/palette-mode` =
   "default" uses `~/.config/by-mgr/default-palette.json`, otherwise a
   present `~/.cache/by-mgr/selected-palette.json` is the palette.
   Explicit source flags always win over the contract.

## Usage

```
huehub palette --wallpaper <image> --light|--dark   # print palette + derived colors
huehub palette --wallpaper <image> --light --json   # raw palette JSON only
huehub palette --wallpaper <image> --light --engine hellwal
huehub palette --palette <file.json> --light        # static palette file (implies --engine static)
huehub palette --light --json                       # no source: palette selection contract decides
```

## License

GPL-3.0. wallust itself is MIT.
