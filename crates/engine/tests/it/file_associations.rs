//! The files Pluma opens are the files its installers say it opens: every extension the macOS
//! bundle, the desktop entry and the Windows registrations associate with the app is one File ›
//! Open reads, and each format Pluma also writes opens again from what it wrote. (The installer
//! lists themselves are checked against `OPEN_EXTS` in `apps/pluma/src/tests.rs`.)

use pluma_engine::Session;
use pluma_engine::cmd::fileio::{FORMATS, OPEN_EXTS, UNASSOCIATED_EXTS, read_extensions, readable_format};
use serde_json::{Value, json};

fn associated() -> Vec<&'static str> {
    OPEN_EXTS.iter().copied().filter(|e| !UNASSOCIATED_EXTS.contains(e)).collect()
}

fn drawing() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({"width": 200, "height": 200, "artboards": 1})).unwrap();
    s.execute("shape.rectangle", &json!({"x": 20, "y": 20, "width": 120, "height": 80})).unwrap();
    s
}

/// The file `document.serialize` returned: base64 bytes, or the text of an SVG in UTF-8.
fn bytes(v: &Value) -> String {
    match v["dataBase64"].as_str() {
        Some(data) => data.to_owned(),
        None => pluma_format::base64_encode(v["text"].as_str().expect("dataBase64 or text").as_bytes()),
    }
}

#[test]
fn every_associated_extension_is_one_pluma_reads_in_any_case() {
    for ext in associated() {
        assert!(readable_format(ext).is_some(), ".{ext}");
        assert!(readable_format(&ext.to_uppercase()).is_some(), ".{}", ext.to_uppercase());
    }
}

#[test]
fn every_associated_format_pluma_writes_opens_again() {
    let mut reopened = 0;
    for f in FORMATS.iter().filter(|f| f.read && f.write) {
        let mut s = drawing();
        let saved = s.execute("document.serialize", &json!({"format": f.id})).unwrap_or_else(|e| panic!("{}: {e}", f.id));
        for ext in read_extensions(f).iter().filter(|e| associated().contains(e)) {
            let mut again = Session::new();
            let name = format!("book.{ext}");
            let opened = again
                .execute("document.open", &json!({"name": name, "dataBase64": bytes(&saved)}))
                .unwrap_or_else(|e| panic!("{name} as {}: {e}", f.id));
            assert!(opened["title"].is_string(), "{name}: {opened}");
            assert!(again.doc().is_ok(), "{name} left no document open");
            reopened += 1;
        }
    }
    assert!(reopened >= 10, "only {reopened} associated formats were round-tripped");
}

#[test]
fn a_file_that_is_no_associated_format_is_refused_without_a_crash() {
    for ext in associated() {
        let mut s = Session::new();
        let junk = pluma_format::base64_encode(b"definitely not this format");
        assert!(s.execute("document.open", &json!({"name": format!("junk.{ext}"), "dataBase64": junk})).is_err(), ".{ext}");
    }
}
