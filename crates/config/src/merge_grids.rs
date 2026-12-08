//! Grid part of the three-way merge: every grid by identity, and the order they are in.
//!
//! Each side's grids pair with the base's by [`pair`], not by name alone, so renaming or
//! deleting one of two grids that share a name leaves the other paired with itself. Grids new on
//! both sides pair by name, the nth new grid of a name with the nth on the other side.
//! The order comes from whichever side moved grids that both sides have: a move made here
//! survives the shell's pin edits, and a move made in the file survives edits made here.

use tessera_core::Grid;

use crate::grid_pair::pair;
use crate::merge::pick;

/// A base grid by index, or a grid new on its side by name and position among new equal names.
#[derive(Clone, PartialEq, Debug)]
enum Key {
    Base(usize),
    New(String, usize),
}
type Keyed<'a> = Vec<(Key, &'a Grid)>;

/// The grids of `side`, keyed by the base grid each one is.
fn keyed<'a>(base: &[Grid], side: &'a [Grid]) -> Keyed<'a> {
    let mut counts: Vec<(&str, usize)> = vec![];
    let mut new = |name: &'a str| match counts.iter_mut().find(|(s, _)| *s == name) {
        Some((_, n)) => {
            *n += 1;
            *n
        }
        None => {
            counts.push((name, 0));
            0
        }
    };
    side.iter()
        .zip(pair(base, side))
        .map(|(g, b)| (b.map_or_else(|| Key::New(g.name.clone(), new(&g.name)), Key::Base), g))
        .collect()
}

fn keys(k: &Keyed) -> Vec<Key> {
    k.iter().map(|(k, _)| k.clone()).collect()
}

fn find(k: &Keyed, key: &Key) -> Option<Grid> {
    k.iter().find(|(kk, _)| kk == key).map(|(_, g)| (*g).clone())
}

/// The keys of `a` that `b` also has, in `a`'s order.
fn common(a: &[Key], b: &[Key]) -> Vec<Key> {
    a.iter().filter(|k| b.contains(k)).cloned().collect()
}

/// True when `side` put the grids it shares with `base` in another order.
fn moved(base: &[Key], side: &[Key]) -> bool {
    common(side, base) != common(base, side)
}

/// Every key of both sides, in the order of the side that moved grids (mine when both did).
/// Keys only the other side has go right after the key before them on that side.
/// Returns the order and whether both sides moved grids differently.
fn merged_order(base: &[Key], mine: &[Key], theirs: &[Key]) -> (Vec<Key>, bool) {
    let (mine_moved, theirs_moved) = (moved(base, mine), moved(base, theirs));
    let conflict = mine_moved && theirs_moved && common(mine, theirs) != common(theirs, mine);
    let (lead, other) = if mine_moved || !theirs_moved { (mine, theirs) } else { (theirs, mine) };
    let mut out = lead.to_vec();
    let mut at = 0;
    for k in other {
        match out.iter().position(|o| o == k) {
            Some(p) => at = p + 1,
            None => {
                out.insert(at, k.clone());
                at += 1;
            }
        }
    }
    (out, conflict)
}

/// Merged grids, whether both sides changed something differently, and whether the order of
/// the grids kept from `mine` changed.
pub fn merge_grids(base: &[Grid], mine: &[Grid], theirs: &[Grid]) -> (Vec<Grid>, bool, bool) {
    if mine == base {
        let reordered = moved(&keys(&keyed(base, base)), &keys(&keyed(base, theirs)));
        return (theirs.to_vec(), false, reordered);
    }
    let (kb, km, kt) = (keyed(base, base), keyed(base, mine), keyed(base, theirs));
    let (order, mut conflict) = merged_order(&keys(&kb), &keys(&km), &keys(&kt));
    let mut out = vec![];
    let mut kept = vec![];
    for key in order {
        let (g, c) = pick(&find(&kb, &key), &find(&km, &key), &find(&kt, &key));
        conflict |= c;
        if g.is_some() {
            kept.push(key);
        }
        out.extend(g);
    }
    let reordered = moved(&keys(&km), &kept);
    (out, conflict, reordered)
}

/// Grids of `after` that are new or differ from `before`, and grids missing from `after`.
pub fn differing(before: &[Grid], after: &[Grid]) -> Vec<Grid> {
    let (kb, ka) = (keyed(before, before), keyed(before, after));
    let mut out: Vec<Grid> =
        ka.iter().filter(|(k, g)| find(&kb, k).as_ref() != Some(*g)).map(|(_, g)| (*g).clone()).collect();
    out.extend(kb.iter().filter(|(k, _)| find(&ka, k).is_none()).map(|(_, g)| (*g).clone()));
    out
}
