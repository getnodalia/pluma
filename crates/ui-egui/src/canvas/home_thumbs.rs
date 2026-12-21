//! Thumbnails of the Home screen's recent files, from the shared `nodalia_theme::thumbs`: drawn on
//! a background thread, cached on disk by path, size and time, and bounded. A Pluma document, an
//! SVG and a PDF are drawn (its first page); other files and the web build show the card's glyph.

use std::cell::RefCell;

use nodalia_theme::thumbs::{self, Thumbnail, Thumbs};

/// Files larger than this are not read for a thumbnail, by kind: a document and an SVG are read
/// whole, a PDF is parsed and drawn, which costs more.
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PDF_BYTES: u64 = 24 * 1024 * 1024;

thread_local! {
    static STORE: RefCell<Thumbs> = RefCell::new(Thumbs::new("pluma", std::sync::Arc::new(|path| render(path.to_str()?))));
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

/// Read and draw a file: its artboards (or its art, without any) on white.
fn render(path: &str) -> Option<Thumbnail> {
    let name = path.to_ascii_lowercase();
    let size = std::fs::metadata(path).ok()?.len();
    let (doc, first_only) = if pluma_format::is_native_name(&name) {
        if size > MAX_DOCUMENT_BYTES {
            return None;
        }
        (pluma_format::load(&std::fs::read(path).ok()?).ok()?, false)
    } else if name.ends_with(".svg") || name.ends_with(".svgz") {
        if size > MAX_DOCUMENT_BYTES {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        (pluma_svg::import(&pluma_svg::text_of(&bytes).ok()?).ok()?, false)
    } else if name.ends_with(".pdf") {
        if size > MAX_PDF_BYTES {
            return None;
        }
        (pluma_pdf::import(&std::fs::read(path).ok()?).ok()?, true)
    } else {
        return None;
    };
    let region = if first_only { doc.artboards.first().map(|a| a.rect) } else { doc.artboards.iter().map(|a| a.rect).reduce(|a, b| a.union(b)) }
        .or_else(|| doc.art_bounds())?;
    let longer = region.width().max(region.height());
    if !longer.is_finite() || longer <= 0.0 {
        return None;
    }
    let img = pluma_render::Renderer::new().render_region(&doc, region, f64::from(thumbs::SIZE) / longer, true);
    // `Thumbnail::fit` keeps it within the shared size even when rounding added a pixel.
    Thumbnail::fit(img.width, img.height, &img.to_straight())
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
        let junk = dir.join("junk.pluma");
        std::fs::write(&junk, b"\x00\xffnot a document").unwrap();
        assert!(render(junk.to_str().unwrap()).is_none());
        assert!(render(dir.join("missing.pluma").to_str().unwrap()).is_none());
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
    fn a_document_is_drawn_within_the_shared_size() {
        let dir = scratch("doc");
        let path = dir.join("a.pluma");
        let doc = pluma_doc::Document::new(400.0, 200.0);
        std::fs::write(&path, pluma_format::save_file(&doc)).unwrap();
        let t = render(path.to_str().unwrap()).expect("a thumbnail");
        assert_eq!(t.width.max(t.height), thumbs::SIZE);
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
        assert_eq!((t.width, t.height), (thumbs::SIZE, thumbs::SIZE / 2));
        let mid = ((t.height / 2 * t.width + t.width / 2) * 4) as usize;
        assert_eq!(&t.rgba[mid..mid + 3], &[0x33, 0x66, 0xcc]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
