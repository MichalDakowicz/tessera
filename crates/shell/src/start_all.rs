//! The Start home view's All list: installed apps (shortcuts and Store apps from the search
//! index) A to Z under letter headers. Rebuilt on the UI thread as scan batches arrive.

use super::start_home::Line;
use super::start_search::Entry;

/// The All list over `index`: apps only, one per name, under letter headers. Names that start
/// with no letter come first under "#"; then by letter, and by name within it.
pub(super) fn lines(index: &[Entry]) -> Vec<Line> {
    let key = |i: usize| {
        let l = letter(&index[i].name);
        (l != '#', l, &index[i].lname)
    };
    let mut apps: Vec<usize> = (0..index.len()).filter(|&i| index[i].is_app).collect();
    apps.sort_by(|&a, &b| key(a).cmp(&key(b)));
    apps.dedup_by(|a, b| index[*a].lname == index[*b].lname);
    let mut out = Vec::with_capacity(apps.len() + 28);
    let mut head = None;
    for i in apps {
        let l = letter(&index[i].name);
        if head != Some(l) {
            out.push(Line::Letter(l));
            head = Some(l);
        }
        out.push(Line::App(i));
    }
    out
}

/// The header letter of `name`: its first letter in upper case, or "#".
fn letter(name: &str) -> char {
    match name.chars().next() {
        Some(c) if c.is_alphabetic() => c.to_uppercase().next().unwrap_or(c),
        _ => '#',
    }
}
