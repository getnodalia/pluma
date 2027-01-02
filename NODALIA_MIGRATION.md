# Nodalia migration: Pluma

Category: secondary app.
Status: renamed to Pluma, NDL interface, as of 2026-11-13. Evidence: the pull request that adds this file.

## Current state

2027-01-01 · `nodalia-raster` · Pluma now decodes static clipboard PNGs and supported Windows DIBs in Foundation. Windows copy keeps the original PNG and offers an opaque BMP composited over white. For non-interlaced PNGs it needs only one RGBA scanline alongside the RGB buffer. Adam7 uses a full destination. APNG and unsupported DIB variants keep the compatibility reader. The default allocation limit also applies to the expanded RGBA size on the direct paths.

An isolated macOS ARM64 release benchmark ran the Windows bitmap conversion on the same 4096 × 3072 PNG in 21 alternating process pairs. Median peak RSS fell from 136.95 to 75.00 MiB and median conversion time from 42.77 to 40.15 ms. The decoded output matched on that image and 256 smaller synthetic images. The measurements exclude the system clipboard and the editor.

2026-12-31 · `nodalia-raster` · EPS thumbnails and imported TIFF or EPSI previews use Foundation for PNG output. EMF, WMF and PICT bitmaps use the same encoder. Thumbnails and metafile bitmaps lend the straight RGBA buffer to the encoder, removing one full copy. TIFF and JPEG input still use the existing decoders.

An isolated macOS test encoded a 4096 × 3072 image with the same Raster encoder in fresh processes, with and without a copy. Avoiding the copy reduced median peak RSS by about 48 MiB across two series of seven alternating pairs. This measures the copy in isolation. An independent PNG decoder recovered all 6,139,110 pixels across 96 samples, including RGB under zero alpha. The two encoder implementations may produce different compressed bytes.

2026-12-31 · `nodalia-raster` · Foundation reads RLE4, RLE8, RGB555 and RGB565. Sampling BMP and QOI now fills the final RGBA buffer directly. Tests cover header-only dimensions, exact allowances and truncated payloads.

A Linux release harness compared the two sampling paths in fresh processes, with the input already in memory. Median peak RSS over three runs for a 6000 × 4000 two-colour pattern was 188,528 → 118,384 KiB for 8-bit indexed BMP and 165,744 → 95,564 KiB for RGB QOI. Both paths checked every pixel against the same pattern. This measures the removal of one temporary RGB image, not the memory footprint of the editor.

2026-12-30 · `nodalia-raster` · Foundation reads standard Windows BMP and QOI into the final RGB or RGBA buffer. Tests cover palette expansion, transparent RGB, truncated data and separate sample and placement allowances. RLE and profiled BMP retain the compatibility reader.

2026-12-30 · `nodalia-raster` · Foundation reduces RGBA8 pictures with a single intermediate row for triangle filtering. Tests compare opaque and alpha-weighted reductions with the reference filter, including asymmetric and one-pixel outputs.

2026-12-30 · `nodalia-raster` · Image Trace reads static PNG samples in stored coordinates and encodes straight RGBA with Foundation. For non-interlaced sources the reduction and outline mask use one source line at a time. Tests cover clear colours, uneven block boundaries, deep alpha and a damaged final checksum.

2026-12-30 · `nodalia-raster` · Foundation measures expanded PNG samples before the first IDAT payload and streams reduced previews with a checked final row. Tests cover a 16-bit transparency key, a one-byte budget shortfall and a damaged final checksum.

2026-12-30 · `nodalia-raster` · Foundation reads static PNG samples, including Adam7, packed palettes, transparency and 16-bit channels. Foundation also reads bounded ICC profiles. APNG and nonstandard profiles retain the compatibility reader.

2026-12-29 · `nodalia-raster` · Foundation encodes recoloured images, ink plates, linked previews and clipboard pixels. Grayscale conversion compacts the decoded buffer in place.

2026-12-29 · `nodalia-raster` · Foundation reads PNG, JPEG, TIFF, WebP and BMP density. PNG edits keep the original pixel stream. JPEG keeps the JFIF preference with an EXIF fallback.

Pure-Rust vector illustration app (egui), MIT OR Apache-2.0. Cargo git dependencies come from getnodalia/foundation and nodalia-design. The gate, FreeBSD,
Nix, packaging lint, AGENTS.md and git-sources checks call getnodalia/foundation's reusable
workflows pinned by commit. SonarCloud was removed; CodeQL and Scorecard remain.

## Desired state

No workflow, dependency or document depends on a repository outside Nodalia; Pluma has its own release workflow; the
interface follows Foundation's [NDL standard](https://github.com/getnodalia/foundation/blob/main/standards/ndl.md).

## Inherited dependencies still pending

None.

Resolved: fonts, translations and the shared libraries come from getnodalia/foundation's vendor branches, and nothing in `Cargo.toml` names another organisation.

## Technical debt

- The native file's signature (`"format": "vectorcraft"`), the format's id in the command API
  and the name of the editing data a PDF carries keep the old name: they are what files saved
  before the rename are read by.

## Reusable Nodalia components

PNG exports use the Foundation raster filters for both borrowed data and generated rows. Interlacing, opaque alpha removal and packing palette indices use four temporary scanlines regardless of image height. The compressor and output file have separate storage.

Foundation 1.0 reads and writes native envelopes, inline assets and gzip streams. The editor and plug-ins share one format library. File and clipboard detection accept short compressed prefixes. Versions 1 to 4 and the existing read limits are preserved. The format crate uses `flate2` only in tests.

The shared UI now depends directly on Foundation 1.0 for translations and font builds.
SVG parsing and DXF text decoding use the same Foundation packages as the rest of the application.
The [snapshot catalogue](https://github.com/getnodalia/foundation/blob/fe9cc98193667c786689be0b338d2c423c64c5fa/status/direct-libraries.json)
records the source and dependency revisions. Keep the 0.x forwarding packages out of Cargo.lock when updating these libraries.

SVG data URLs use the padded, single-line encoder in Foundation’s `nodalia-base64`.
The `pluma-svg` tests cover the binary alphabet, line length and both padding cases.

getnodalia/foundation (vendored crates, fonts, translations, reusable workflows);
getnodalia/nodalia-design (theme, icons).

## NDL

Done in the pull request that renamed the app: the Nodalia theme with Pluma's accent is the
default (Classic and Modern stay in Preferences), the panels are islands, the header has the
hamburger menu (About, Preferences, Keyboard Shortcuts, Quit), the light and dark choice lives in
Preferences only, NDL's round window controls are drawn on Linux only (switchable to the
desktop's), macOS keeps native controls, Windows gets Windows-style
buttons in the app's own bar (`nodalia-caption`), and on Linux the menus are exported over
D-Bus to the shell's global menu where the shell has one.

## Risks and priorities

1. Releases still run the inherited release workflow.
2. Windows ARM64 packaging still runs the inherited workflow.

## Recommended order

1. A Foundation release workflow, tested with a dry run, then Pluma's release on it.
2. A Foundation Windows ARM64 workflow.
3. Screenshots of the NDL interface in the README and on the website.

## What the first agent should do

1. Read AGENTS.md and this file.
2. Pick the first item of "Recommended order".

## Releases

Pluma releases through `release-auto.yml` like every Nodalia app (Foundation's `release-tag` and
`release-publish`, with `release-linux.yml`, `release-macos.yml` and `release-windows.yml`).
