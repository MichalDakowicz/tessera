//! Spotting keys the schema does not know, so a misspelling is reported instead of being
//! silently deleted by the next save (serde ignores unknown keys).

use serde_json::Value;

/// True when `given` has an object key that `known` (a default's JSON) lacks, at any depth
/// where both are objects.
pub(crate) fn has_unknown_keys(given: &Value, known: &Value) -> bool {
    let (Value::Object(g), Value::Object(k)) = (given, known) else { return false };
    g.iter().any(|(key, v)| k.get(key).is_none_or(|kv| has_unknown_keys(v, kv)))
}

const GRID_KEYS: [&str; 5] = ["name", "placement", "columns", "rows", "slots"];

/// A grid object with a key outside the schema, in itself or in any of its slots.
pub(crate) fn grid_has_unknown_keys(grid: &Value) -> bool {
    let Value::Object(o) = grid else { return false };
    o.keys().any(|k| !GRID_KEYS.contains(&k.as_str()))
        || o.get("slots").and_then(Value::as_array).is_some_and(|s| s.iter().any(slot_has_unknown_keys))
}

fn slot_has_unknown_keys(slot: &Value) -> bool {
    let Value::Object(o) = slot else { return false };
    let known: &[&str] = match o.get("kind").and_then(Value::as_str) {
        Some("empty") => &["kind"],
        Some("app") => &["kind", "path", "label"],
        Some("folder") => &["kind", "path", "label", "open"],
        Some("group") => &["kind", "label", "items"],
        // An unknown kind already makes the file unclean.
        _ => return false,
    };
    (o.get("kind").and_then(Value::as_str) == Some("folder")
        && o.get("open").is_some_and(|v| !matches!(v.as_str(), Some("explorer" | "contents"))))
        || o.keys().any(|k| !known.contains(&k.as_str()))
        || o.get("items").and_then(Value::as_array).is_some_and(|s| s.iter().any(slot_has_unknown_keys))
}
