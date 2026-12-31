//! Thumbnails of the Home screen's recent files, from the shared `nodalia_theme::thumbs`: drawn on
//! a background thread, cached on disk by path, size and time, and bounded. Every format File ›
//! Open reads is drawn (only the first page of a PDF or `.ai`); what cannot be read, and the web
//! build, show the card's glyph.

use std::cell::RefCell;

use nodalia_theme::thumbs::{Thumbnail, Thumbs};
use pluma_engine::cmd::fileio;

/// Files larger than this are not read for a thumbnail: most are read whole, while a PDF, an `.ai`
/// or an EPS is interpreted as well, which costs more.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_INTERPRETED_BYTES: u64 = 32 * 1024 * 1024;

/// The longer side of a thumbnail, in pixels: the Home shows them up to 240 points tall, on
/// screens of two pixels to the point.
const SIDE: u32 = 480;

thread_local! {
    static STORE: RefCell<Thumbs> = RefCell::new(Thumbs::sized("pluma", SIDE, std::sync::Arc::new(|path| render(path.to_str()?))));
}

/// The thumbnail of `path` (its texture and size) once it is drawn; the first call starts it.
/// `None` while it is drawing, when the file has none, and with thumbnails off (`enabled`).
pub(super) fn get(ctx: &egui::Context, path: &str, enabled: bool) -> Option<(egui::TextureId, egui::Vec2)> {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        if store.enabled() != enabled {
            store.set_enabled(enabled);
        }
        store.get(ctx, path)
    })
}

/// Empty the disk cache (Preferences › Clear Thumbnail Cache). Returns the bytes freed.
pub(crate) fn clear() -> u64 {
    STORE.with(|store| store.borrow_mut().clear())
}

/// The bytes of the disk cache.
pub(crate) fn cache_bytes() -> u64 {
    STORE.with(|store| store.borrow().cache_bytes())
}

/// Read and draw a file as File › Open reads it: its artboards (or its art, without any) on white.
/// The format comes from the content, so the name does not matter.
fn render(path: &str) -> Option<Thumbnail> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let interpreted = bytes.starts_with(b"%PDF") || pluma_pdf::is_postscript(&bytes);
    if interpreted && size > MAX_INTERPRETED_BYTES {
        return None;
    }
    let options = fileio::LoadOptions { pages: bytes.starts_with(b"%PDF").then(|| "1".to_owned()), ..Default::default() };
    // The readers recurse as deep as the file nests: more room than a worker thread has.
    pluma_doc::depth::with_deep_stack(|| {
        let loaded = fileio::load_with(path, &bytes, &options).ok()?;
        draw(&loaded.doc)
    })
}

fn draw(doc: &pluma_doc::Document) -> Option<Thumbnail> {
    let region = doc.artboards.iter().map(|a| a.rect).reduce(|a, b| a.union(b)).or_else(|| doc.art_bounds())?;
    let longer = region.width().max(region.height());
    if !longer.is_finite() || longer <= 0.0 {
        return None;
    }
    // The document's own profiles, so CMYK art keeps its colours.
    let img = pluma_color::cms::with_active(pluma_engine::cmd::colormgmt::doc_cms(doc), || {
        pluma_render::Renderer::new().render_region(doc, region, f64::from(SIDE) / longer, true)
    });
    // `Thumbnail::fit_to` keeps it within the size even when rounding added a pixel.
    Thumbnail::fit_to(SIDE, img.width, img.height, &img.to_straight())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pluma-home-thumb-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_that_is_not_a_document_has_no_thumbnail() {
        let dir = scratch("junk");
        let junk = dir.join("junk.plu");
        std::fs::write(&junk, b"\x00\xffnot a document").unwrap();
        assert!(render(junk.to_str().unwrap()).is_none());
        assert!(render(dir.join("missing.plu").to_str().unwrap()).is_none());
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"hello").unwrap();
        assert!(render(text.to_str().unwrap()).is_none());
        for bad in ["bad.svg", "bad.pdf"] {
            let p = dir.join(bad);
            std::fs::write(&p, b"<<not a file").unwrap();
            assert!(render(p.to_str().unwrap()).is_none(), "{bad}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_document_is_drawn_within_the_thumbnail_size() {
        let dir = scratch("doc");
        let path = dir.join("a.plu");
        let doc = pluma_doc::Document::new(400.0, 200.0);
        std::fs::write(&path, pluma_format::save_file(&doc)).unwrap();
        let t = render(path.to_str().unwrap()).expect("a thumbnail");
        assert_eq!(t.width.max(t.height), SIDE);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_svg_is_drawn() {
        let dir = scratch("svg");
        let path = dir.join("a.svg");
        std::fs::write(
            &path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="150"><rect width="300" height="150" fill="#3366cc"/></svg>"##,
        )
        .unwrap();
        let t = render(path.to_str().unwrap()).expect("a thumbnail");
        assert_eq!((t.width, t.height), (SIDE, SIDE / 2));
        let mid = ((t.height / 2 * t.width + t.width / 2) * 4) as usize;
        assert_eq!(&t.rgba[mid..mid + 3], &[0x33, 0x66, 0xcc]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Daniel's recent files had no picture: EPS and `.ai` were not drawn.
    #[test]
    fn an_eps_is_drawn_whatever_its_name() {
        let dir = scratch("eps");
        let eps = b"%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 200 100\n%%EndComments\n0.2 0.4 0.8 setrgbcolor\nnewpath 0 0 moveto 200 0 lineto 200 100 lineto 0 100 lineto closepath fill\nshowpage\n%%EOF\n";
        for name in ["a.eps", "a.EPS", "a.ai", "a.ps"] {
            let path = dir.join(name);
            std::fs::write(&path, eps).unwrap();
            let t = render(path.to_str().unwrap()).unwrap_or_else(|| panic!("a thumbnail of {name}"));
            assert_eq!((t.width, t.height), (SIDE, SIDE / 2), "{name}");
            let mid = ((t.height / 2 * t.width + t.width / 2) * 4) as usize;
            assert!(t.rgba[mid + 2] > t.rgba[mid] + 60, "the blue square of {name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A raster file opens in Pluma, so its card shows it too.
    #[test]
    fn a_picture_is_drawn() {
        let dir = scratch("png");
        let path = dir.join("a.png");
        let png = pluma_render::Renderer::new()
            .render_region(&pluma_doc::Document::new(40.0, 20.0), pluma_geom::Rect::new(0.0, 0.0, 40.0, 20.0), 1.0, true)
            .to_png()
            .unwrap();
        std::fs::write(&path, png).unwrap();
        assert!(render(path.to_str().unwrap()).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
