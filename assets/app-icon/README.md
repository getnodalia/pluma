# Pluma app icon

**Figure:** René Descartes. He gave geometry its coordinates, the basis of vector drawing.

**Style:** the figure in flat colours, head and shoulders, with skin, hair and clothes each in
their own tones and the features in a layer of ink, full colour, over one big drawing of its trade: a Bézier curve with its handles. Pure vector:
no raster, no gradients. Nodalia icon family: one historical figure per app, one treatment per suite.

**Tile:** 512 × 512 viewBox, rounded square `rx=112`, clipped; no border or roundel.

**Provenance:** the portrait is "Portret van René Descartes René Descartes (titel op object), RP-P-1910-4588.jpg" from
[Wikimedia Commons](https://commons.wikimedia.org/wiki/File:Portret_van_René_Descartes_René_Descartes_(titel_op_object),_RP-P-1910-4588.jpg) (CC0). It was redrawn in flat pieces.
Licence: see [LICENSE.txt](LICENSE.txt).

**Linux:** the hicolor icons (`hicolor/scalable` and every PNG size) put the tile on the Nodalix
app grid, like the Colloid icons around it: a 224 px tile inside a 256 px canvas (16 px margin),
a 51.5 px corner radius and a soft shadow. Every file is made by
`tools/app-icon` in [nodalia-design](https://github.com/getnodalia/nodalia-design). macOS, the Windows `.ico` and the
1024 px render keep the full-bleed tile. The window and taskbar icon on Windows is the 256 px
hicolor PNG, so it has the Linux margin and shadow.

## Files

| File | What | Used by |
|---|---|---|
| `pluma.svg` | master: the vector drawing on the full-bleed tile (canonical) |
| `pluma-small.svg` | lighter 512 px version; also the web favicon where there is one |
| `pluma-1024.png` | full tile, 1024 px | docs, store listings |
| `pluma-macos-512.png` | tile with Apple margin, 512 px | runtime Dock icon (`apps/pluma/src/main.rs`) |
| `pluma.icns` | macOS icon set, 16 to 1024 px | `cargo xtask bundle` (`CFBundleIconFile`) |
| `pluma.ico` | Windows icon, 16 to 256 px | `apps/pluma/build.rs` (embedded in the `.exe`) |
| `hicolor/<size>/apps/dev.danielmiguelt.Pluma.png` | Linux theme icons, 16 to 512 px; the 256 one is also the runtime icon on Windows and Linux, the 128 one the brand mark in the app bar and About box (`crates/ui-egui/src/brand.rs`) | `packaging/linux/dev.danielmiguelt.Pluma.desktop` |
| `hicolor/scalable/apps/dev.danielmiguelt.Pluma.svg` | Linux scalable icon | as above |

## How it reaches each OS

- **macOS:** the app sets the Dock / app-switcher icon at runtime (`ViewportBuilder::with_icon`); the
  `.app` from `cargo xtask bundle` carries `pluma.icns`.
- **Windows:** `build.rs` embeds `pluma.ico` and VERSIONINFO with `winresource` (taskbar, Start
  menu, Explorer, Alt-Tab); the runtime icon covers the title bar.
- **Linux:** install `packaging/linux/dev.danielmiguelt.Pluma.desktop` to `share/applications/` and
  `hicolor/` to `share/icons/`, with a copy of each `dev.danielmiguelt.Pluma.*` icon named
  `dev.danielmiguelt.Pluma.*`: the `.desktop` file's `Icon=` is that name (`packaging/linux/package.sh` does both). The app sets its Wayland app ID / X11 class to
  `dev.danielmiguelt.Pluma`, so the dock matches the window to the launcher.

## Regenerate

From a checkout of [nodalia-design](https://github.com/getnodalia/nodalia-design):

```bash
python3 tools/app-icon/apply.py pluma PATH/TO/pluma --old PATH/TO/pluma/assets/app-icon/pluma-1024.png
```

It writes every file here again, each in its own format, size and grid.
