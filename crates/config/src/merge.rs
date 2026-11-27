//! Three-way merge of the settings app's config with what is now on disk.
//!
//! `base` is what the app last read or wrote, `mine` the in-memory edits, `theirs` the file
//! now (a hand edit, or the shell's pins). Each unit (the theme, the taskbar and search
//! sections, and every grid by name) takes whichever side changed it; when both did, mine
//! wins and that is reported as a conflict.

use tessera_core::{decode_config_bytes, Config, Grid, PINNED_GRID};

pub struct Merged {
    pub cfg: Config,
    /// What was taken from the file: "theme", "taskbar", "search", "pins", "grids".
    pub taken: Vec<&'static str>,
    /// Both sides changed the same unit; mine was kept.
    pub conflict: bool,
}

/// The config in `bytes` as the settings app sees it (defaults for none or unreadable).
pub fn parse_base(bytes: Option<&[u8]>) -> Config {
    bytes.and_then(decode_config_bytes).map(|t| Config::load_lenient(&t)).unwrap_or_default()
}

/// One unit: the value to keep, and whether both sides changed it differently.
fn pick<T: PartialEq + Clone>(base: &T, mine: &T, theirs: &T) -> (T, bool) {
    if mine == base {
        (theirs.clone(), false)
    } else if theirs == base || mine == theirs {
        (mine.clone(), false)
    } else {
        (mine.clone(), true)
    }
}

pub fn merge(base: &Config, mine: &Config, theirs: &Config) -> Merged {
    let mut conflict = false;
    let mut taken = vec![];
    let mut section = |name: &'static str, c: bool, changed: bool| {
        conflict |= c;
        if changed {
            taken.push(name);
        }
    };
    let (theme, c) = pick(&base.theme, &mine.theme, &theirs.theme);
    section("theme", c, theme != mine.theme);
    let (taskbar, c) = pick(&base.taskbar, &mine.taskbar, &theirs.taskbar);
    section("taskbar", c, taskbar != mine.taskbar);
    let (search, c) = pick(&base.search, &mine.search, &theirs.search);
    section("search", c, search != mine.search);
    let (start, c) = pick(&base.start, &mine.start, &theirs.start);
    section("start", c, start != mine.start);
    let (grids, c) = merge_grids(&base.grids, &mine.grids, &theirs.grids);
    conflict |= c;
    for g in differing(&mine.grids, &grids) {
        let name = if g.name == PINNED_GRID { "pins" } else { "grids" };
        if !taken.contains(&name) {
            taken.push(name);
        }
    }
    Merged { cfg: Config { theme, taskbar, grids, search, start }, taken, conflict }
}

type Keyed<'a> = Vec<((String, usize), &'a Grid)>;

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

fn find(k: &Keyed, key: &(String, usize)) -> Option<Grid> {
    k.iter().find(|(kk, _)| kk == key).map(|(_, g)| (*g).clone())
}

fn merge_grids(base: &[Grid], mine: &[Grid], theirs: &[Grid]) -> (Vec<Grid>, bool) {
    if mine == base {
        return (theirs.to_vec(), false);
    }
    let (kb, km, kt) = (keyed(base), keyed(mine), keyed(theirs));
    let order: Vec<&(String, usize)> =
        km.iter().chain(kt.iter().filter(|(k, _)| find(&km, k).is_none())).map(|(k, _)| k).collect();
    let mut out = vec![];
    let mut conflict = false;
    for key in order {
        let (g, c) = pick(&find(&kb, key), &find(&km, key), &find(&kt, key));
        conflict |= c;
        out.extend(g);
    }
    (out, conflict)
}

/// Grids of `after` that are new or differ from `before`, and grids missing from `after`.
fn differing(before: &[Grid], after: &[Grid]) -> Vec<Grid> {
    let (kb, ka) = (keyed(before), keyed(after));
    let mut out: Vec<Grid> =
        ka.iter().filter(|(k, g)| find(&kb, k).as_ref() != Some(*g)).map(|(_, g)| (*g).clone()).collect();
    out.extend(kb.iter().filter(|(k, _)| find(&ka, k).is_none()).map(|(_, g)| (*g).clone()));
    out
}

pub fn conflict_message(backup_name: &str) -> String {
    format!(
        "config.json was also changed outside settings. Your version was kept; the other was saved as {backup_name}."
    )
}

pub fn taken_message(taken: &[&str]) -> String {
    format!("Changes made outside settings were kept: {}", taken.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::{Placement, Slot};

    fn pinned(paths: &[&str]) -> Grid {
        Grid {
            name: PINNED_GRID.into(),
            placement: Placement::InTaskbar,
            columns: 1,
            rows: 1,
            slots: paths.iter().map(|p| Slot::App { path: (*p).into(), label: None }).collect(),
        }
    }

    fn with_opacity(c: &Config, o: u8) -> Config {
        let mut c = c.clone();
        c.theme.opacity = o;
        c
    }

    #[test]
    fn mine_only_wins() {
        let base = Config::default();
        let mine = with_opacity(&base, 50);
        let m = merge(&base, &mine, &base);
        assert_eq!(m.cfg, mine);
        assert!(m.taken.is_empty() && !m.conflict);
    }

    #[test]
    fn theirs_only_wins_and_is_named() {
        let base = Config::default();
        let theirs = Config { grids: vec![pinned(&["a"])], ..with_opacity(&base, 40) };
        let m = merge(&base, &base, &theirs);
        assert_eq!(m.cfg, theirs);
        assert_eq!(m.taken, ["theme", "pins"]);
        assert!(!m.conflict);
    }

    #[test]
    fn both_changed_keeps_mine_as_conflict() {
        let base = Config::default();
        let (mine, theirs) = (with_opacity(&base, 50), with_opacity(&base, 30));
        let m = merge(&base, &mine, &theirs);
        assert_eq!(m.cfg, mine);
        assert!(m.conflict);
        assert!(m.taken.is_empty());
        assert!(conflict_message("config.json.bad").contains("config.json.bad"));
    }

    #[test]
    fn shell_pins_and_user_theme_are_both_kept() {
        let base = Config { grids: vec![pinned(&["a"])], ..Config::default() };
        let mine = with_opacity(&base, 50);
        let theirs = Config { grids: vec![pinned(&["a", "b"])], ..base.clone() };
        let m = merge(&base, &mine, &theirs);
        assert_eq!(m.cfg.theme.opacity, 50);
        assert_eq!(m.cfg.grids, vec![pinned(&["a", "b"])]);
        assert_eq!(m.taken, ["pins"]);
        assert!(!m.conflict);
    }

    #[test]
    fn grids_merge_by_name() {
        let other = Grid { name: "Other".into(), ..pinned(&["x"]) };
        let base = Config { grids: vec![pinned(&["a"]), other.clone()], ..Config::default() };
        let renamed = Grid { name: "Other 2".into(), ..other.clone() };
        let mine = Config { grids: vec![pinned(&["a"]), renamed.clone()], ..base.clone() };
        let theirs = Config { grids: vec![pinned(&["a", "b"]), other], ..base.clone() };
        let m = merge(&base, &mine, &theirs);
        // Pinned comes from the shell; "Other" was renamed here, which is not a conflict.
        assert_eq!(m.cfg.grids, vec![pinned(&["a", "b"]), renamed]);
        assert!(!m.conflict);
    }

    #[test]
    fn base_defaults_when_nothing_remembered() {
        assert_eq!(parse_base(None), Config::default());
        assert_eq!(parse_base(Some(b"{ bad")), Config::default());
    }
}
