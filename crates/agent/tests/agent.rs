//! The tools as an agent uses them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nodalia_assistant::{Host, Lang};
use pluma_agent::Editor;
use pluma_engine::Session;
use serde_json::{Value, json};

fn call(s: &mut Session, tool: &str, input: Value) -> Result<Value, String> {
    Editor::new(s, Lang::English).call(tool, &input)
}

fn poster() -> Value {
    json!({"elements": [
        {"type": "rect", "at": [0, 0, 1080, 1080], "fill": {"gradient": ["#0b3d5c", "#08131f"]}},
        {"type": "ellipse", "at": [690, 120, 260, 260], "fill": "#f2a65a", "shadow": {"distance": 12, "size": 30}},
        {"type": "line", "at": [90, 640, 400, 1], "stroke": {"color": "#f2a65a", "width": 6}},
        {"type": "text", "at": [90, 680, 900, 140], "text": "Summer Concert", "size": 110, "color": "#ffffff", "name": "Headline"},
        {"type": "text", "at": [90, 850, 900, 60], "text": "Saturday in the park", "size": 40, "color": "#cfe3f0", "opacity": 90},
    ]})
}

fn objects(s: &mut Session) -> Vec<Value> {
    call(s, "read_design", json!({})).unwrap()["objects"].as_array().unwrap().clone()
}

#[test]
fn a_whole_design_from_nothing_reads_back_looks_and_is_one_undo_step() {
    let mut s = Session::new();
    assert!(call(&mut s, "compose", poster()).unwrap_err().contains("no document"));
    call(&mut s, "start_design", json!({"format": "square"})).unwrap();
    let before = Editor::new(&mut s, Lang::English).undo_depth();
    let made = call(&mut s, "compose", poster()).unwrap();
    assert_eq!(made["added"].as_array().unwrap().len(), 5);
    assert_eq!(Editor::new(&mut s, Lang::English).undo_depth(), before + 1);

    let list = objects(&mut s);
    assert_eq!(list.len(), 5, "{list:?}");
    assert_eq!(list[0]["kind"], "Rectangle");
    assert_eq!(list[3]["text"], "Summer Concert");
    assert_eq!(list[3]["name"], "Headline");
    assert_eq!(list[3]["size"], 110.0);
    assert_eq!(list[4]["opacity"], 90.0);
    assert_eq!(call(&mut s, "read_design", json!({})).unwrap()["selected"], json!([]));

    assert_eq!(call(&mut s, "review_design", json!({})).unwrap()["findings"], json!([]));
    let seen = Editor::new(&mut s, Lang::English).call_rich("view_design", &json!({"max_side": 300})).unwrap();
    assert_eq!(seen.images.len(), 1);

    Editor::new(&mut s, Lang::English).undo(1).unwrap();
    assert!(objects(&mut s).is_empty());
}

#[test]
fn a_failed_compose_changes_nothing() {
    let mut s = Session::new();
    call(&mut s, "start_design", json!({"background": "#112233"})).unwrap();
    let before = Editor::new(&mut s, Lang::English).undo_depth();
    let err = call(
        &mut s,
        "compose",
        json!({"elements": [{"type": "rect", "at": [0, 0, 10, 10], "fill": "#ffffff"}, {"type": "rect", "at": [0, 0, 10, 10], "fill": "red"}]}),
    )
    .unwrap_err();
    assert!(err.contains("element 2") && err.contains("Nothing was changed"), "{err}");
    assert_eq!(objects(&mut s).len(), 1);
    assert_eq!(Editor::new(&mut s, Lang::English).undo_depth(), before);
}

#[test]
fn review_finds_faint_tiny_and_overlapping_text() {
    let mut s = Session::new();
    call(&mut s, "start_design", json!({})).unwrap();
    call(
        &mut s,
        "compose",
        json!({"elements": [
            {"type": "text", "at": [90, 90, 600, 100], "text": "Pale words", "size": 60, "color": "#eeeeee"},
            {"type": "text", "at": [90, 95, 600, 100], "text": "Dark words", "size": 60},
            {"type": "text", "at": [90, 900, 600, 40], "text": "small print", "size": 8},
        ]}),
    )
    .unwrap();
    let found = call(&mut s, "review_design", json!({})).unwrap()["findings"].to_string();
    for part in ["faint", "lie on each other", "hard to read"] {
        assert!(found.contains(part), "{part}: {found}");
    }
}

#[test]
fn files_stay_with_the_person() {
    let mut s = Session::new();
    call(&mut s, "start_design", json!({})).unwrap();
    for (id, params) in [("file.save", json!({})), ("file.place", json!({"path": "/etc/hostname"})), ("command.batch", json!({"commands": []}))] {
        let err = call(&mut s, "run_command", json!({"command": id, "params": params})).unwrap_err();
        assert!(err.contains("not available"), "{id}: {err}");
    }
    let found = call(&mut s, "list_commands", json!({"query": "rectangle"})).unwrap().to_string();
    assert!(found.contains("shape.rectangle"), "{found}");
}

#[test]
fn a_batch_of_commands_is_one_undo_step() {
    let mut s = Session::new();
    call(&mut s, "start_design", json!({})).unwrap();
    let before = Editor::new(&mut s, Lang::English).undo_depth();
    call(
        &mut s,
        "run_commands",
        json!({"steps": [
            {"command": "shape.rectangle", "params": {"x": 10, "y": 10, "width": 100, "height": 50}},
            {"command": "paint.setFill", "params": {"color": "#ff0000"}},
        ]}),
    )
    .unwrap();
    assert_eq!(Editor::new(&mut s, Lang::English).undo_depth(), before + 1);
    assert_eq!(objects(&mut s)[0]["fill"], "#ff0000");
}
