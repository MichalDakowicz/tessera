//! Grid part of the three-way merge: every grid by name, and the order they are in.
//!
//! Grids pair up by name, the nth grid of a repeated name with the nth one on the other side.
//! The order comes from whichever side moved grids that both sides have: a move made here
//! survives the shell's pin edits, and a move made in the file survives edits made here.

use tessera_core::Grid;

use crate::merge::pick;

type Key = (String, usize);
type Keyed<'a> = Vec<(Key, &'a Grid)>;

/// Grids by name (the nth grid of a repeated name matches the nth one on the other side).
fn keyed(grids: &[Grid]) -> Keyed<'_> {
    let mut counts: Vec<(&str, usize)> = vec![];
    grids
        .iter()
        .map(|g| {
            let n = match counts.iter_mut().find(|(s, _)| *s == g.name) {
                Some((_, n)) => {
                    *n += 1;
                    *n
                }
                None => {
                    counts.push((&g.name, 0));
                    0
                }
            };
            ((g.name.clone(), n), g)
        })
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
        let reordered = moved(&keys(&keyed(base)), &keys(&keyed(theirs)));
        return (theirs.to_vec(), false, reordered);
    }
    let (kb, km, kt) = (keyed(base), keyed(mine), keyed(theirs));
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
    let (kb, ka) = (keyed(before), keyed(after));
    let mut out: Vec<Grid> =
        ka.iter().filter(|(k, g)| find(&kb, k).as_ref() != Some(*g)).map(|(_, g)| (*g).clone()).collect();
    out.extend(kb.iter().filter(|(k, _)| find(&ka, k).is_none()).map(|(_, g)| (*g).clone()));
    out
}
