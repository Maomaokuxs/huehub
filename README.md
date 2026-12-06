# huehub

A color palette extractor: it takes a palette from one of several
extractor backends and prints it as JSON (plus the derived theme
colors). huehub only extracts — distribution to KDE/GTK/apps lives in
theme-sync.sh.

## What it does

1. **Extract** — pluggable backends, each returning the same palette
   shape (16 colors + background / foreground / cursor, the
   wallust/hellwal JSON shape). All but md3 are external commands:
   - **wallust**: `wallust run -q -s -b resized -c salience
     -p light16|dark16 -k -w <image>`, JSON via the user's own
     `~/.config/wallust/wallust.toml` template
     (`~/.cache/by-mgr/wallust-palette.json`).
   - **hellwal**: `hellwal -i <image> -j --skip-term-colors --no-cache
     -l|-d`. hellwal cannot decode webp/avif, so on failure it retries
     with theme-sync.sh's thumbnail (`~/.cache/by-mgr/work-small.png`,
     only when its id file proves it is the same image) and then with
     an ffmpeg conversion of the original.
   - **md3**: native Material Design 3, in-process
     (`mcu-material-color`, Apache-2.0): decode (format sniffed) ->
     128x128 -> Celebi quantize -> score -> seed -> `CorePalette::of`
     (2021 classic) -> 16 colors + theme colors. The palette is used
     verbatim (no saturation boost); the theme colors come straight
     from the scheme (bg=surface, fg=on_surface, accent/muted =
     primary/secondary at `[md3] light_tone`, default 40; dark stays
     tone 80). Quadrants run md3 per quadrant too (each quadrant gets
     its own seed and 16 colors); `--quadrant-theme` picks theme colors
     from the four MD3 palettes with the same rules as wallust/hellwal.
   - **static**: a hand-designed palette JSON file in the same shape.
     This is the "default scheme" input: the palette is used verbatim,
     no wallpaper involved; the day derivation uses the palette's
     background as its anchor color.

   Engine selection: `--engine` > `THEME_ENGINE` env >
   `~/.config/huehub/config.toml` `engine` > `hellwal` (default). If the
   selected engine fails, the next one in the chain is tried (wallust,
   then hellwal); if none works, the command fails with a clear message
   instead of printing a stale palette.

   Each backend runs as its own process, so the wallust CAM16-view bug
   (a process-global `OnceLock` that made the second `gen_colors` call in
   one process silently wrong) cannot happen here: one CLI invocation
   computes exactly one palette. md3 is the exception: it runs
   in-process, but its extraction is pure functions with no shared
   mutable state, so the same guarantee holds.

   Per-engine fine tuning (`~/.config/huehub/config.toml`): each engine
   has an optional `[tune.<engine>]` section (wallust / hellwal / md3 /
   static) with three optional keys — `saturation` (multiplier, default
   1.0), `hue` (shift in degrees, default 0), `brightness` (lightness
   multiplier, default 1.0). The tune runs in HLS space after extraction
   and covers the palette and the theme colors together (for md3 the
   scheme theme colors too; for `--quadrant-theme` the four palettes are
   tuned before the picking rules run; the day derivation's image mean
   gets the same tune). A missing section or key means "no change";
   values are clamped and a bad value never stops huehub. The global
   `[saturation]` boost and `[md3] light_tone` are unchanged and run
   before the tune.
2. **Derive** — computes the theme colors (BG/FG/ACCENT/MUTED) with the
   same formulas `theme-sync.sh` uses. There is no Monet/HCT remapping
   step: the derived colors come straight from the palette. For md3,
   the theme colors come straight from the MD3 scheme (see above), not
   from the palette derivation — except with `--quadrant-theme`, which
   uses the quadrant derivation for every engine (the picking rules
   run on the same 16-color shape md3 produces).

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
