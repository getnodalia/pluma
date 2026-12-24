//! `compose`: a whole design in one call, built from the same commands the tools in the window run.

use serde_json::{Value, json};

use crate::{Editor, args};

/// The most elements one call adds.
pub const MOST_ELEMENTS: usize = 200;
/// Shape elements an agent can ask for.
pub const SHAPES: [&str; 3] = ["rect", "ellipse", "line"];

impl Editor<'_> {
    pub(crate) fn compose(&mut self, input: &Value) -> Result<Value, String> {
        let origin = self.origin()?;
        let elements = args::list(input, "elements", MOST_ELEMENTS)?;
        let remove = args::list(input, "remove", MOST_ELEMENTS)?;
        if elements.is_empty() && remove.is_empty() {
            return Err("`elements` is empty: say what to add".into());
        }
        let mut gone = Vec::new();
        for id in remove {
            gone.push(id.as_u64().ok_or("`remove` holds object ids, from read_design")?);
        }
        if !gone.is_empty() {
            self.exec("object.delete", json!({ "ids": gone }))?;
        }
        let mut added = Vec::new();
        for (i, element) in elements.iter().enumerate() {
            let made = self.element(element, origin).map_err(|e| format!("element {}: {e}", i + 1))?;
            added.push(made);
        }
        // Nothing left selected: the selection's bar would cover the design the person is looking at.
        self.exec("select.none", json!({}))?;
        Ok(json!({ "added": added, "removed": gone.len() }))
    }

    fn element(&mut self, e: &Value, origin: (f64, f64)) -> Result<Value, String> {
        let kind = args::text(e, "type")?.ok_or("`type` is missing")?;
        let [x, y, w, h] = args::rect(e, "at")?.ok_or("`at` is missing: [x, y, width, height]")?;
        let at = [x + origin.0, y + origin.1, w, h];
        let id = if kind == "text" { self.add_text(e, at)? } else { self.add_shape(kind, e, at)? };
        self.finish(e, id)?;
        Ok(json!({ "id": id, "type": kind }))
    }

    fn add_shape(&mut self, kind: &str, e: &Value, [x, y, w, h]: [f64; 4]) -> Result<u64, String> {
        let made = match kind {
            "rect" => {
                let mut params = json!({"x": x, "y": y, "width": w, "height": h});
                if let Some(radius) = args::number(e, "radius", 0.0, args::FARTHEST)? {
                    params["radius"] = json!(radius);
                }
                self.exec("shape.rectangle", params)?
            }
            "ellipse" => self.exec("shape.ellipse", json!({"x": x, "y": y, "width": w, "height": h}))?,
            "line" => self.exec("shape.line", json!({"x1": x, "y1": y, "x2": x + w, "y2": y + h}))?,
            other => return Err(format!("`type` is `{other}`; use text, rect, ellipse or line")),
        };
        let id = made.get("id").and_then(Value::as_u64).ok_or("no shape was made")?;
        self.exec("select.set", json!({ "ids": [id] }))?;
        let stroke = stroke(e)?;
        // A line is its stroke; a shape with no `fill` is only its outline.
        let fill = if kind == "line" { None } else { fill(e)? };
        match fill {
            Some(fill) => self.exec("paint.setFill", fill)?,
            None => self.exec("paint.setFill", json!({"none": true}))?,
        };
        match stroke {
            Some((color, width)) => {
                self.exec("paint.setStroke", json!({ "color": color }))?;
                self.exec("stroke.set", json!({ "weight": width }))?;
            }
            None if kind == "line" => return Err("a line needs a `stroke` with a color and a width".into()),
            None => {
                self.exec("paint.setStroke", json!({"none": true}))?;
            }
        }
        Ok(id)
    }

    fn add_text(&mut self, e: &Value, [x, y, w, h]: [f64; 4]) -> Result<u64, String> {
        let words = args::text(e, "text")?.filter(|t| !t.trim().is_empty()).ok_or("a text element needs `text`")?;
        let size = args::number(e, "size", 1.0, 1296.0)?.ok_or("a text element needs `size`")?;
        let align = args::text(e, "align")?.unwrap_or("left");
        if !matches!(align, "left" | "center" | "right") {
            return Err("`align` is left, center or right".into());
        }
        let mut params = json!({
            "x": x, "y": y, "text": words, "size": size,
            "color": args::color(e, "color")?.unwrap_or("#000000"),
            "justify": align,
            "area": {"width": w, "height": h, "fit": "autoHeight"},
        });
        for key in ["font", "style"] {
            if let Some(v) = args::text(e, key)? {
                params[key] = json!(v);
            }
        }
        let made = self.exec("text.create", params)?;
        let id = made.get("id").and_then(Value::as_u64).ok_or("no text was made")?;
        self.exec("select.set", json!({ "ids": [id] }))?;
        let mut set = serde_json::Map::new();
        if let Some(t) = args::number(e, "tracking", -500.0, 5000.0)? {
            set.insert("tracking".into(), json!(t));
        }
        if let Some(l) = args::number(e, "leading", 1.0, 3000.0)? {
            set.insert("leading".into(), json!(l));
        }
        if !set.is_empty() {
            self.exec("text.setStyle", Value::Object(set))?;
        }
        Ok(id)
    }

    /// Name, opacity, blend mode and shadow, which every element can have. The element is selected.
    fn finish(&mut self, e: &Value, id: u64) -> Result<(), String> {
        if let Some(name) = args::text(e, "name")? {
            self.exec("layer.setProps", json!({"id": id, "name": name}))?;
        }
        let mut see = serde_json::Map::new();
        if let Some(opacity) = args::number(e, "opacity", 0.0, 100.0)? {
            see.insert("opacity".into(), json!(opacity));
        }
        if let Some(blend) = args::text(e, "blend")? {
            see.insert("blend".into(), json!(blend));
        }
        if !see.is_empty() {
            self.exec("transparency.set", Value::Object(see))?;
        }
        if let Some(s) = e.get("shadow").filter(|s| !s.is_null()) {
            if !s.is_object() {
                return Err("`shadow` must be an object".into());
            }
            let distance = args::number(s, "distance", 0.0, 1000.0)?.unwrap_or(8.0);
            self.exec(
                "effect.apply",
                json!({"effect": "stylize.dropShadow", "params": {
                    "x": 0, "y": distance,
                    "blur": args::number(s, "size", 0.0, 500.0)?.unwrap_or(18.0),
                    "opacity": args::number(s, "opacity", 0.0, 100.0)?.unwrap_or(25.0),
                    "color": args::color(s, "color")?.unwrap_or("#000000"),
                }}),
            )?;
        }
        Ok(())
    }
}

/// The `paint.setFill` params for a colour or a gradient.
fn fill(e: &Value) -> Result<Option<Value>, String> {
    match e.get("fill") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(c)) => {
            args::check_color(c, "fill")?;
            Ok(Some(json!({ "color": c })))
        }
        Some(g) if g.get("gradient").is_some() => {
            let stops = args::list(g, "gradient", 8)?;
            if stops.len() < 2 {
                return Err("`gradient` needs at least two colours".into());
            }
            let last = (stops.len() - 1) as f64;
            let mut out = Vec::new();
            for (i, s) in stops.iter().enumerate() {
                let c = s.as_str().ok_or("`gradient` holds colours")?;
                args::check_color(c, "gradient")?;
                out.push(json!({"offset": i as f64 / last, "color": c}));
            }
            let angle = args::number(g, "angle", -360.0, 360.0)?.unwrap_or(-90.0);
            let kind = args::text(g, "style")?.unwrap_or("linear");
            Ok(Some(json!({"gradient": {"kind": kind, "stops": out, "angle": angle}})))
        }
        Some(_) => Err("`fill` is a colour, or {\"gradient\": [colours]}".into()),
    }
}

/// Colour and width of the outline asked for.
fn stroke(e: &Value) -> Result<Option<(&str, f64)>, String> {
    let Some(s) = e.get("stroke").filter(|s| !s.is_null()) else { return Ok(None) };
    let color = args::color(s, "color")?.ok_or("`stroke` needs a `color`")?;
    let width = args::number(s, "width", 0.1, 500.0)?.ok_or("`stroke` needs a `width`")?;
    Ok(Some((color, width)))
}
