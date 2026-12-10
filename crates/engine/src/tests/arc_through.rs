//! `shape.arcThroughPoints`: the Three Point Arc, an open circular arc from a start point through a
//! second point to an end point, from given points or from three selected anchor points.

use pluma_geom::Point;
use serde_json::{Value, json};

use crate::*;

const C: &str = "shape.arcThroughPoints";

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 400, "height": 400})).unwrap();
    s
}

fn id_of(v: &Value) -> NodeId {
    NodeId(v["id"].as_u64().unwrap())
}

fn undo_len(s: &Session) -> usize {
    s.doc().unwrap().history.undo.len()
}

#[test]
fn the_arc_starts_and_ends_on_the_given_points_and_passes_through_the_middle_one() {
    let mut s = session();
    let out = s.execute(C, &json!({"points": [[10, 100], [60, 80], [110, 100]]})).unwrap();
    let id = id_of(&out);
    let n = s.doc().unwrap().doc.node(id).unwrap().clone();
    let path = n.path_data().unwrap();
    let sp = &path.subpaths[0];
    assert!(!sp.closed);
    assert_eq!(sp.anchors.first().unwrap().p, Point::new(10.0, 100.0));
    assert_eq!(sp.anchors.last().unwrap().p, Point::new(110.0, 100.0));
    let miss = path.nearest(Point::new(60.0, 80.0)).unwrap().4;
    assert!(miss < 0.1, "misses the middle point by {miss}");
    // The circle through them: centre (60, 152.5), radius 72.5.
    assert_eq!((out["cx"].as_f64(), out["radius"].as_f64()), (Some(60.0), Some(72.5)), "{out}");
    assert_eq!(s.doc().unwrap().selection.objects.iter().copied().collect::<Vec<_>>(), vec![id]);
}

#[test]
fn closed_closes_with_the_chord() {
    let mut s = session();
    let id = id_of(&s.execute(C, &json!({"points": [[10, 100], [60, 80], [110, 100]], "closed": true})).unwrap());
    let n = s.doc().unwrap().doc.node(id).unwrap().clone();
    assert!(n.path_data().unwrap().subpaths[0].closed);
}

#[test]
fn three_selected_anchor_points_give_the_arc() {
    let mut s = session();
    let path = id_of(&s.execute("path.create", &json!({"anchors": [{"x": 10, "y": 100}, {"x": 60, "y": 80}, {"x": 110, "y": 100}]})).unwrap());
    s.execute("select.set", &json!({"ids": [path.0]})).unwrap();
    let out = s.execute(C, &json!({})).unwrap();
    assert_eq!(out["radius"].as_f64().map(|r| (r * 1e6).round() / 1e6), Some(72.5), "{out}");
}

#[test]
fn bad_points_are_an_error_and_draw_nothing() {
    let mut s = session();
    let undo = undo_len(&s);
    for params in [
        json!({"points": [[0, 0], [1, 1], [2, 2]]}),
        json!({"points": [[0, 0], [0, 0], [2, 2]]}),
        json!({"points": [[0, 0], [1, 1]]}),
        json!({"points": [[0, 0], [1, 1], [2, 0], [3, 3]]}),
        json!({"points": "abc"}),
        json!({"points": [[0, 0], [1, 1], [2, null]]}),
        json!({"points": [[0, 0], [1, 1], [2, 0]], "closed": "yes"}),
        json!({}),
    ] {
        assert!(s.execute(C, &params).is_err(), "{params}");
    }
    assert_eq!(undo_len(&s), undo);
}
