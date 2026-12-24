//! Reading a tool's input: an agent's numbers are checked before they reach the document, and the
//! message says what was expected.

use serde_json::Value;

/// No coordinate or size is larger than this, in points.
pub const FARTHEST: f64 = 100_000.0;

pub fn text<'v>(input: &'v Value, key: &str) -> Result<Option<&'v str>, String> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(format!("`{key}` must be text")),
    }
}

pub fn flag(input: &Value, key: &str) -> Result<Option<bool>, String> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("`{key}` must be true or false")),
    }
}

/// A number between `low` and `high`.
pub fn number(input: &Value, key: &str, low: f64, high: f64) -> Result<Option<f64>, String> {
    let Some(v) = input.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    match v.as_f64().filter(|n| n.is_finite() && *n >= low && *n <= high) {
        Some(n) => Ok(Some(n)),
        None => Err(format!("`{key}` must be a number from {low} to {high}")),
    }
}

/// `[x, y, width, height]` in points, with a width and height above zero.
pub fn rect(input: &Value, key: &str) -> Result<Option<[f64; 4]>, String> {
    let Some(v) = input.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
    let bad = || format!("`{key}` must be [x, y, width, height] in points, with a width and height above 0");
    let list = v.as_array().filter(|a| a.len() == 4).ok_or_else(bad)?;
    let mut out = [0.0; 4];
    for (slot, value) in out.iter_mut().zip(list) {
        *slot = value.as_f64().filter(|n| n.is_finite() && n.abs() <= FARTHEST).ok_or_else(bad)?;
    }
    if out[2] <= 0.0 || out[3] <= 0.0 {
        return Err(bad());
    }
    Ok(Some(out))
}

/// The entries of a list, at most `most` of them.
pub fn list<'v>(input: &'v Value, key: &str, most: usize) -> Result<&'v [Value], String> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) if a.len() <= most => Ok(a),
        Some(Value::Array(a)) => Err(format!("`{key}` holds {} entries and takes at most {most}: use more than one call", a.len())),
        Some(_) => Err(format!("`{key}` must be a list")),
    }
}

/// `#rrggbb`: Pluma takes transparency as `opacity`, never in the colour.
pub fn color<'v>(input: &'v Value, key: &str) -> Result<Option<&'v str>, String> {
    let Some(c) = text(input, key)? else { return Ok(None) };
    check_color(c, key)?;
    Ok(Some(c))
}

pub fn check_color(c: &str, key: &str) -> Result<(), String> {
    let digits = c.strip_prefix('#').unwrap_or("");
    if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(format!("`{key}` must be a colour such as \"#ffcc00\""))
    }
}
