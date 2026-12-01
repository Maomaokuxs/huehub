# huehub

A color distribution hub: it takes a palette from one of several
extractor backends and distributes it to KDE Plasma color schemes.
The hub only distributes — it never cares where the palette came from.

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
   applying a stale scheme.

   Each backend runs as its own process, so the wallust CAM16-view bug
   (a process-global `OnceLock` that made the second `gen_colors` call
   in one process silently wrong) cannot happen here: one CLI
   invocation computes exactly one palette.
2. **Derive** — computes the theme colors (BG/FG/ACCENT/MUTED) with the
   same formulas `theme-sync.sh` uses, then maps the palette onto the
   roles a KDE color scheme needs. Roles that have a direct palette
   counterpart use that color verbatim; the rest are deterministic
   mixes of the theme colors. There is no Monet/HCT remapping step:
   the KDE colors *are* the palette colors.
3. **Distribute** — writes `MaterialYouLight`/`MaterialYouDark`
   `.colors` files (plus the `2.colors` copies and the
   darker-titlebar variants), applies the requested scheme with
   `plasma-apply-colorscheme`, and writes the SHA-1 of the applied
   file to `kdeglobals` as `ColorSchemeHash`.

## Usage

```
huehub palette --wallpaper <image> --light|--dark   # print palette + derived colors + roles
huehub palette --wallpaper <image> --light --engine hellwal
huehub palette --palette <file.json> --light        # static palette file (implies --engine static)
huehub apply --wallpaper <image> --light|--dark     # generate + apply
huehub apply --wallpaper <image> --light --dry-run  # print the .colors files
```

## License

GPL-3.0. The distribution logic here is a from-scratch reimplementation;
it does not contain code from kde-material-you-colors (GPL-3.0, by
luisbocanegra), which was only used as a behavioral reference for the
`.colors` file format. wallust itself is MIT.
