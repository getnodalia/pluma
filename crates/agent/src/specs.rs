//! The tools as a model reads them: what each does, and what it takes.

use nodalia_assistant::ToolSpec;
use serde_json::{Value, json};

use crate::compose::{MOST_ELEMENTS, SHAPES};
use crate::read::FORMATS;

fn tool(name: &str, description: &str, schema: Value, read_only: bool, visual: bool) -> ToolSpec {
    ToolSpec { name: name.into(), description: description.into(), schema, read_only, visual }
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required})
}

fn words(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn number(description: &str) -> Value {
    json!({"type": "number", "description": description})
}

fn box_(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": 4, "maxItems": 4, "description": description})
}

fn element() -> Value {
    let mut kinds = vec!["text"];
    kinds.extend(SHAPES);
    object(
        json!({
            "type": {"type": "string", "enum": kinds, "description": "What to add"},
            "at": box_("[x, y, width, height] in points from the artboard's top left corner. A text wraps inside this box (its height grows to fit); a line goes from (x, y) to (x+width, y+height), and needs a width and height above 0"),
            "name": words("The object's name in the Layers panel"),
            "fill": json!({"description": "\"#rrggbb\", or {\"gradient\": [\"#top\", \"#bottom\"], \"angle\": -90, \"style\": \"linear|radial\"}; angle is degrees counter-clockwise, -90 runs top to bottom. A shape with no fill is only its stroke"}),
            "stroke": object(json!({"color": words("\"#rrggbb\""), "width": number("points")}), &["color", "width"]),
            "radius": number("Corner radius of a rectangle, points"),
            "opacity": number("0 to 100"),
            "blend": words("Blend mode, e.g. \"Multiply\", \"Screen\", \"Overlay\""),
            "shadow": object(json!({"distance": number("points"), "size": number("softness, points"), "opacity": number("0 to 100"), "color": words("\"#000000\" by default")}), &[]),
            "text": words("The words of a text element; \\n starts a new line"),
            "size": number("Text size in points"),
            "font": words("Font family; leave it out for the default"),
            "style": words("Font style, e.g. \"Bold\", \"Italic\", \"Regular\""),
            "color": words("Text colour, \"#rrggbb\""),
            "align": {"type": "string", "enum": ["left", "center", "right"]},
            "leading": number("Line height in points; automatic by default"),
            "tracking": number("Letter spacing in thousandths of an em"),
        }),
        &["type", "at"],
    )
}

/// The tools that are Pluma's own; the command registry's come after them.
pub fn own() -> Vec<ToolSpec> {
    let formats: Vec<&str> = FORMATS.iter().map(|f| f.0).collect();
    vec![
        tool(
            "read_design",
            "The open document: its artboards, and every object from the bottom up with its id, kind, name, place, paints, and the words, font and size of texts.",
            object(json!({}), &[]),
            true,
            false,
        ),
        tool(
            "view_design",
            "Look at an artboard as it is now. Do this after composing, and after any change that can be seen.",
            object(
                json!({"max_side": number("Longest side of the picture in pixels, 128 to 2048"), "artboard": number("0-based, the first by default")}),
                &[],
            ),
            true,
            true,
        ),
        tool(
            "review_design",
            "Check the design for mistakes: text that does not fit its box, runs off the artboard, is too small or too faint to read, or lies on other text.",
            object(json!({}), &[]),
            true,
            false,
        ),
        tool(
            "start_design",
            "Open a new document. Choose a format, or give width and height in points.",
            object(
                json!({
                    "format": {"type": "string", "enum": formats, "description": "A usual size (square by default); width and height override it"},
                    "width": number("points"),
                    "height": number("points"),
                    "background": words("\"#rrggbb\", \"white\" or \"transparent\"; white by default"),
                    "name": words("The document's name"),
                }),
                &[],
            ),
            false,
            false,
        ),
        tool(
            "compose",
            "Add the whole design, or a whole part of it, in one call: rectangles, ellipses, lines and texts, from the back to the front. One undo step, all or nothing.",
            object(
                json!({
                    "elements": {"type": "array", "maxItems": MOST_ELEMENTS, "items": element(), "description": "Back to front"},
                    "remove": {"type": "array", "items": {"type": "integer"}, "description": "Object ids to delete first, to redo part of the design"},
                }),
                &["elements"],
            ),
            false,
            false,
        ),
    ]
}
