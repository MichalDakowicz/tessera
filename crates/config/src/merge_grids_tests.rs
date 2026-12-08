//! Grid merge tests: moves made here or in the file survive the other side's edits.

use tessera_core::{load_file, write_atomic, Config, Grid, Loaded, Placement, Slot, PINNED_GRID};

use crate::grid_order::move_grid;
use crate::merge::merge;
use crate::merge_grids::merge_grids;

fn grid(name: &str, placement: Placement, paths: &[&str]) -> Grid {
    let slots = paths.iter().map(|p| Slot::App { path: (*p).into(), label: None }).collect();
    Grid { name: name.into(), placement, columns: 3, rows: 1, slots }
}

fn start(name: &str) -> Grid {
    grid(name, Placement::NextToStart, &["x"])
}

fn names(grids: &[Grid]) -> Vec<&str> {
    grids.iter().map(|g| g.name.as_str()).collect()
}

fn with_slot(g: &Grid, path: &str) -> Grid {
    let mut g = g.clone();
    g.slots.push(Slot::App { path: path.into(), label: None });
    g
}

#[test]
fn a_move_here_survives_shell_pin_edits() {
    let pins = grid(PINNED_GRID, Placement::InTaskbar, &["a"]);
    let base = vec![start("A"), start("B"), pins.clone()];
    let mut mine = base.clone();
    assert_eq!(move_grid(&mut mine, 1, false), Some(0));
    let theirs = vec![start("A"), start("B"), with_slot(&pins, "b")];
    let m = merge(&cfg(&base), &cfg(&mine), &cfg(&theirs));
    assert_eq!(m.cfg.grids, vec![start("B"), start("A"), with_slot(&pins, "b")]);
    assert_eq!(m.taken, ["pins"]);
    assert!(!m.conflict);
}

#[test]
fn a_move_in_the_file_survives_slot_edits_here() {
    let base = vec![start("A"), start("B")];
    let mine = vec![with_slot(&start("A"), "y"), start("B")];
    let theirs = vec![start("B"), start("A")];
    let (out, conflict, reordered) = merge_grids(&base, &mine, &theirs);
    assert_eq!(out, vec![start("B"), with_slot(&start("A"), "y")]);
    assert!(!conflict && reordered);
    let m = merge(&cfg(&base), &cfg(&mine), &cfg(&theirs));
    assert_eq!(m.taken, ["grids"]);
    // Nothing changed here: the file is taken as it is, order and all.
    let (out, conflict, reordered) = merge_grids(&base, &base, &theirs);
    assert_eq!((out, conflict, reordered), (theirs, false, true));
}

#[test]
fn both_moving_keeps_this_order_and_reports_only_a_real_clash() {
    let base = vec![start("A"), start("B"), start("C")];
    let mine = vec![start("C"), start("A"), start("B")];
    let (out, conflict, _) = merge_grids(&base, &mine, &[start("B"), start("A"), start("C")]);
    assert_eq!(names(&out), ["C", "A", "B"]);
    assert!(conflict);
    let (out, conflict, reordered) = merge_grids(&base, &mine, &mine);
    assert_eq!(names(&out), ["C", "A", "B"]);
    assert!(!conflict && !reordered);
}

#[test]
fn added_grids_stay_where_their_side_put_them() {
    let base = vec![start("A"), start("B")];
    // Added here and moved to the front; the file did not change.
    let mine = vec![start("N"), start("A"), start("B")];
    assert_eq!(names(&merge_grids(&base, &mine, &base).0), ["N", "A", "B"]);
    // Added in the file after A while B moved first here.
    let theirs = vec![start("A"), start("T"), start("B")];
    let (out, conflict, _) = merge_grids(&base, &[start("B"), start("A")], &theirs);
    assert_eq!(names(&out), ["B", "A", "T"]);
    assert!(!conflict);
    // Added in the file after A, and B moved first in the file; added here after B.
    let theirs = vec![start("B"), start("A"), start("T")];
    let mine = vec![start("A"), start("B"), start("N")];
    assert_eq!(names(&merge_grids(&base, &mine, &theirs).0), ["B", "N", "A", "T"]);
}

#[test]
fn a_renamed_duplicate_moves_without_taking_the_other_ones_edits() {
    let tray = |paths: &[&str]| grid("X", Placement::NextToTray, paths);
    let base = vec![tray(&["a"]), start("Y"), tray(&["b"])];
    // The second X gets its own name, then moves before Y.
    let mut mine = base.clone();
    mine[2].name = "X 2".into();
    mine[2].placement = Placement::NextToStart;
    assert_eq!(move_grid(&mut mine, 2, false), Some(1));
    let theirs = vec![tray(&["a", "c"]), start("Y"), tray(&["b"])];
    let (out, conflict, _) = merge_grids(&base, &mine, &theirs);
    assert_eq!(out, vec![tray(&["a", "c"]), mine[1].clone(), start("Y")]);
    assert!(!conflict);
}

#[test]
fn renaming_or_deleting_the_first_duplicate_keeps_an_outside_edit_to_the_second() {
    let tray = |paths: &[&str]| grid("X", Placement::NextToTray, paths);
    let base = vec![tray(&["a"]), start("Y"), tray(&["b"])];
    let theirs = vec![tray(&["a"]), start("Y"), tray(&["b", "c"])];
    // The first X renamed here.
    let mut mine = base.clone();
    mine[0].name = "X 2".into();
    let (out, conflict, _) = merge_grids(&base, &mine, &theirs);
    assert_eq!(out, vec![mine[0].clone(), start("Y"), tray(&["b", "c"])]);
    assert!(!conflict);
    // The first X deleted here.
    let mine = vec![start("Y"), tray(&["b"])];
    let (out, conflict, reordered) = merge_grids(&base, &mine, &theirs);
    assert_eq!(out, vec![start("Y"), tray(&["b", "c"])]);
    assert!(!conflict && !reordered);
    // The first X renamed and moved here, the second edited in the file.
    let mut mine = base.clone();
    mine[0].name = "X 2".into();
    mine[0].placement = Placement::NextToStart;
    assert_eq!(move_grid(&mut mine, 0, true), Some(1));
    let (out, conflict, _) = merge_grids(&base, &mine, &theirs);
    assert_eq!(out, vec![start("Y"), mine[1].clone(), tray(&["b", "c"])]);
    assert!(!conflict);
}

#[test]
fn shell_pins_reach_the_taskbar_pinned_grid_past_a_same_named_one() {
    let shadow = grid(PINNED_GRID, Placement::StartMenu, &["s"]);
    let pins = grid(PINNED_GRID, Placement::InTaskbar, &["a"]);
    let base = vec![shadow.clone(), pins.clone()];
    let theirs = vec![shadow.clone(), with_slot(&pins, "b")];
    // The Start menu grid renamed here.
    let renamed = Grid { name: "Start".into(), ..shadow.clone() };
    let m = merge(&cfg(&base), &cfg(&[renamed.clone(), pins.clone()]), &cfg(&theirs));
    assert_eq!(m.cfg.grids, vec![renamed, with_slot(&pins, "b")]);
    assert_eq!(m.taken, ["pins"]);
    assert!(!m.conflict);
    // The Start menu grid deleted here.
    let m = merge(&cfg(&base), &cfg(std::slice::from_ref(&pins)), &cfg(&theirs));
    assert_eq!(m.cfg.grids, vec![with_slot(&pins, "b")]);
    assert!(!m.conflict);
}

#[test]
fn grids_added_on_both_sides_pair_by_name() {
    let base = vec![start("A")];
    let mine = vec![start("A"), start("N")];
    let (out, conflict, _) = merge_grids(&base, &mine, &mine);
    assert_eq!(names(&out), ["A", "N"]);
    assert!(!conflict);
}

#[test]
fn moved_order_survives_an_atomic_save_and_reload() {
    let d = std::env::temp_dir().join(format!("tessera-grid-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let p = d.join("config.json");
    let mut c = cfg(&[start("A"), grid("Tray", Placement::NextToTray, &["t"]), start("B")]);
    assert_eq!(move_grid(&mut c.grids, 2, false), Some(0));
    write_atomic(&p, &c).unwrap();
    let Loaded::Parsed { cfg: back, clean: true, .. } = load_file(&p) else { panic!("not clean") };
    assert_eq!(names(&back.grids), ["B", "Tray", "A"]);
    assert_eq!(back.grids[1].placement, Placement::NextToTray);
    let _ = std::fs::remove_dir_all(&d);
}

fn cfg(grids: &[Grid]) -> Config {
    Config { grids: grids.to_vec(), ..Config::default() }
}
