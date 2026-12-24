//! The picture an agent looks at, and what is wrong with a design before the person has to say so.

use std::sync::Arc;

use pluma_color::Paint;
use pluma_doc::{Document, Node, NodeId, NodeKind};
use pluma_geom::Rect;
use pluma_render::Renderer;
use pluma_render::encode::{RasterExportOptions, RasterFormat};
use serde_json::{Value, json};

use crate::{Editor, NO_DOCUMENT};

/// Findings of one kind named before the rest are counted.
const NAMED: usize = 6;
/// Text below this share of the artboard's short side is hard to read.
const SMALLEST: f64 = 0.016;
/// The WCAG contrast that large text needs.
const CONTRAST: f64 = 3.0;
/// Longest side of the picture used to judge contrast.
const SAMPLE_SIDE: u32 = 600;

struct Text {
    id: NodeId,
    name: String,
    rect: Rect,
    size: f64,
    color: Option<[f32; 3]>,
}

fn render(doc: &Document, board: Rect, side: u32) -> Result<pluma_render::Rendered, String> {
    let long = board.width().max(board.height());
    if !long.is_finite() || long <= 0.0 {
        return Err("the artboard has no size".into());
    }
    let scale = (f64::from(side) / long).min(4.0);
    pluma_render::raster_size(board, scale)?;
    let opts = RasterExportOptions { background: Some([255; 3]), ..Default::default() }.render_options(RasterFormat::Png);
    Ok(Renderer::new().render_region_with(doc, board, scale, &opts))
}

/// Artboard `index`, at most `side` pixels on its long side, as PNG.
pub fn picture(doc: &Document, index: usize, side: u32) -> Result<Vec<u8>, String> {
    let board = doc.artboards.get(index).ok_or_else(|| format!("there is no artboard {index}"))?.rect;
    render(doc, board, side)?.to_png().map_err(|e| e.to_string())
}

impl Editor<'_> {
    pub(crate) fn review_design(&mut self) -> Result<Value, String> {
        Ok(json!({ "findings": self.findings()? }))
    }

    pub(crate) fn findings(&mut self) -> Result<Vec<String>, String> {
        let doc = Arc::clone(&self.session.active().ok_or(NO_DOCUMENT)?.doc);
        let board = doc.artboards.first().ok_or("the document has no artboard")?.rect;
        let mut texts = Vec::new();
        let mut overflow = Vec::new();
        for layer in &doc.layers {
            collect(layer, 0, &mut texts);
        }
        for t in &texts {
            let node = self.exec("document.node", json!({"id": t.id.0, "summary": true}))?;
            if node.get("overflow").and_then(Value::as_bool) == Some(true) {
                overflow.push(format!("Text `{}` (id {}) does not fit its box: some of it is not shown.", t.name, t.id.0));
            }
        }
        let mut out = named(overflow);
        out.extend(named(outside(board, &texts)));
        out.extend(named(tiny(board, &texts)));
        out.extend(named(faint(&doc, board, &texts)?));
        out.extend(named(on_each_other(&texts)));
        Ok(out)
    }
}

fn collect(node: &Node, depth: usize, out: &mut Vec<Text>) {
    if !node.visible || depth > 32 {
        return;
    }
    if let NodeKind::Text(t) = &node.kind {
        let (Some(rect), Some(run)) = (node.geometric_bounds(), t.runs.first()) else { return };
        let color = match &run.style.fill {
            Paint::Solid { color, .. } => Some(color.to_rgb()),
            _ => None,
        };
        let name = node.name.clone().unwrap_or_else(|| t.runs.iter().map(|r| r.text.as_str()).collect::<String>().chars().take(32).collect());
        out.push(Text { id: node.id, name, rect, size: run.style.size, color });
        return;
    }
    for child in node.children().into_iter().flatten() {
        collect(child, depth + 1, out);
    }
}

fn named(mut found: Vec<String>) -> Vec<String> {
    let more = found.len().saturating_sub(NAMED);
    found.truncate(NAMED);
    if more > 0
        && let Some(last) = found.last_mut()
    {
        last.push_str(&format!(" (and {more} more like it)"));
    }
    found
}

fn outside(board: Rect, texts: &[Text]) -> Vec<String> {
    texts
        .iter()
        .filter(|t| t.rect.x0 < board.x0 - 0.5 || t.rect.y0 < board.y0 - 0.5 || t.rect.x1 > board.x1 + 0.5 || t.rect.y1 > board.y1 + 0.5)
        .map(|t| format!("Text `{}` (id {}) runs off the artboard.", t.name, t.id.0))
        .collect()
}

fn tiny(board: Rect, texts: &[Text]) -> Vec<String> {
    let short = board.width().min(board.height());
    texts
        .iter()
        .filter(|t| t.size < short * SMALLEST)
        .map(|t| format!("Text `{}` (id {}) is only {:.0} on a {short:.0} artboard: hard to read.", t.name, t.id.0, t.size))
        .collect()
}

fn on_each_other(texts: &[Text]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, a) in texts.iter().enumerate() {
        for b in texts.iter().skip(i + 1) {
            let shared = a.rect.intersect(b.rect);
            if shared.width() <= 0.0 || shared.height() <= 0.0 {
                continue;
            }
            if shared.area() * 5.0 > a.rect.area().min(b.rect.area()) {
                out.push(format!("Texts `{}` and `{}` (ids {} and {}) lie on each other.", a.name, b.name, a.id.0, b.id.0));
            }
        }
    }
    out
}

/// Text too close in lightness to what is behind it.
fn faint(doc: &Arc<Document>, board: Rect, texts: &[Text]) -> Result<Vec<String>, String> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let mut behind = (**doc).clone();
    for t in texts {
        if let Some(n) = behind.node_mut(t.id) {
            n.visible = false;
        }
    }
    let img = render(&behind, board, SAMPLE_SIDE)?;
    let scale = (f64::from(img.width) / board.width(), f64::from(img.height) / board.height());
    let mut out = Vec::new();
    for t in texts {
        let Some(color) = t.color else { continue };
        let span = |from: f64, to: f64, scale: f64, size: u32| {
            let a = ((from * scale).floor().max(0.0) as u32).min(size);
            let b = ((to * scale).ceil().max(0.0) as u32).min(size);
            a..b
        };
        let (mut sum, mut n) = (0.0, 0u32);
        for y in span(t.rect.y0 - board.y0, t.rect.y1 - board.y0, scale.1, img.height) {
            for x in span(t.rect.x0 - board.x0, t.rect.x1 - board.x0, scale.0, img.width) {
                let at = (y as usize * img.width as usize + x as usize) * 4;
                let Some(px) = img.pixels.get(at..at + 4) else { continue };
                let channel = |i: usize| f32::from(px.get(i).copied().unwrap_or(0)) / 255.0;
                sum += luminance([channel(0), channel(1), channel(2)]);
                n += 1;
            }
        }
        if n == 0 {
            continue;
        }
        let (a, b) = (sum / f64::from(n), luminance(color));
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        if ratio < CONTRAST {
            out.push(format!(
                "Text `{}` (id {}) is faint against what is behind it (contrast {ratio:.1}, at least {CONTRAST:.0} is needed).",
                t.name, t.id.0
            ));
        }
    }
    Ok(out)
}

fn luminance(c: [f32; 3]) -> f64 {
    let linear = |v: f32| {
        let v = f64::from(v);
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}
