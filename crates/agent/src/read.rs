//! Starting a document and reading what is on it.

use pluma_doc::{NodeId, NodeKind};
use serde_json::{Map, Value, json};

use crate::{Editor, NO_DOCUMENT, args};

/// Name, width, height and unit of the usual sizes.
pub const FORMATS: [(&str, f64, f64, &str); 10] = [
    ("square", 1080.0, 1080.0, "Pixels"),
    ("portrait", 1080.0, 1350.0, "Pixels"),
    ("story", 1080.0, 1920.0, "Pixels"),
    ("landscape", 1920.0, 1080.0, "Pixels"),
    ("web_banner", 1500.0, 500.0, "Pixels"),
    ("logo", 800.0, 800.0, "Pixels"),
    ("a4", 595.0, 842.0, "Points"),
    ("a3", 842.0, 1191.0, "Points"),
    ("poster", 1191.0, 1684.0, "Points"),
    ("business_card", 252.0, 144.0, "Points"),
];

/// The most objects an answer lists.
const MOST_LISTED: usize = 400;
/// How deep groups are followed.
const DEEPEST: usize = 32;

impl Editor<'_> {
    pub(crate) fn start_design(&mut self, input: &Value) -> Result<Value, String> {
        let name = args::text(input, "format")?.unwrap_or("square");
        let (_, w, h, units) = FORMATS.iter().find(|f| f.0 == name).copied().ok_or_else(|| format!("no format `{name}`"))?;
        let width = args::number(input, "width", 1.0, 16_000.0)?.unwrap_or(w);
        let height = args::number(input, "height", 1.0, 16_000.0)?.unwrap_or(h);
        let background = args::text(input, "background")?.unwrap_or("white");
        if !matches!(background, "white" | "transparent") {
            args::check_color(background, "background")?;
        }
        let title = args::text(input, "name")?.unwrap_or("Design");
        let paper = if background == "transparent" { "transparent" } else { "white" };
        self.exec(
            "file.new",
            json!({"width": width, "height": height, "units": units, "name": title, "colorMode": "rgb", "backgroundContents": paper}),
        )?;
        if !matches!(background, "white" | "transparent") {
            self.compose(&json!({"elements": [{"type": "rect", "at": [0, 0, width, height], "fill": background, "name": "Background"}]}))?;
        }
        self.read_design()
    }

    /// Where the first artboard starts: what an agent's `at` is measured from.
    pub(crate) fn origin(&self) -> Result<(f64, f64), String> {
        let doc = &self.session.active().ok_or(NO_DOCUMENT)?.doc;
        let board = doc.artboards.first().ok_or("the document has no artboard")?;
        Ok((board.rect.x0, board.rect.y0))
    }

    pub(crate) fn read_design(&mut self) -> Result<Value, String> {
        let (x, y) = self.origin()?;
        let inspected = self.exec("document.inspect", json!({}))?;
        let state = self.session.active().ok_or(NO_DOCUMENT)?;
        let artboards: Vec<Value> = state
            .doc
            .artboards
            .iter()
            .map(|a| json!({"name": a.name, "at": [a.rect.x0 - x, a.rect.y0 - y, a.rect.width(), a.rect.height()]}))
            .collect();
        let mut objects = Vec::new();
        if let Some(layers) = inspected.get("layers").and_then(Value::as_array) {
            for layer in layers.iter().rev() {
                self.list(layer, (x, y), 0, &mut objects);
            }
        }
        Ok(json!({
            "name": state.doc.title,
            "artboards": artboards,
            "selected": inspected.get("selection"),
            "objects": objects,
        }))
    }

    /// Lists the inspected `node` and what is in it, from the bottom of the stack up.
    fn list(&self, node: &Value, origin: (f64, f64), depth: usize, out: &mut Vec<Value>) {
        if out.len() >= MOST_LISTED || depth > DEEPEST {
            return;
        }
        let kind = node.get("kind").and_then(Value::as_str).unwrap_or_default();
        if kind != "Layer" {
            let mut v = Map::new();
            for key in ["id", "kind", "name", "fill", "stroke", "text", "overflow"] {
                if let Some(value) = node.get(key).filter(|value| !value.is_null()) {
                    v.insert(key.into(), value.clone());
                }
            }
            if node.get("visible") == Some(&Value::Bool(false)) {
                v.insert("visible".into(), false.into());
            }
            if let Some(b) = node.get("bounds") {
                let n = |key| b.get(key).and_then(Value::as_f64).unwrap_or_default();
                v.insert("at".into(), json!([round(n("x") - origin.0), round(n("y") - origin.1), round(n("width")), round(n("height"))]));
            }
            let id = node.get("id").and_then(Value::as_u64).map(NodeId);
            if let Some(n) = id.and_then(|id| self.session.active()?.doc.node(id)) {
                if n.opacity < 1.0 {
                    v.insert("opacity".into(), json!((n.opacity * 100.0).round()));
                }
                if let NodeKind::Text(t) = &n.kind
                    && let Some(run) = t.runs.first()
                {
                    v.insert("font".into(), json!(run.style.font_family));
                    v.insert("size".into(), json!(round(run.style.size)));
                }
            }
            if depth > 0 {
                v.insert("inside_group_depth".into(), depth.into());
            }
            out.push(Value::Object(v));
        }
        let inside = if kind == "Layer" { depth } else { depth + 1 };
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for child in children.iter().rev() {
                self.list(child, origin, inside, out);
            }
        }
    }
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
