//! Folder pages without a window: listing results, the placeholder and its states, the Explorer
//! row, focus, and results that come for a page no longer shown.

use std::ffi::OsString;

use super::*;
use popup_grid::{Source, BACK, EXPLORER};
use popup_grid_footer::{status, EMPTY, LIMITED, LOADING, UNAVAILABLE};
use popup_grid_model::Model;
use popup_grid_nav::Move;
use tessera_core::{Grid, Placement, WINDOWS};

fn px() -> popover::Px {
    popover::Px::new(&WINDOWS.metrics, 96)
}

fn root() -> GridPopup {
    GridPopup::open(Kind::Pin(0), Model::open_root_folder("Docs".into(), r"C:\Docs".into()), &px(), (1000, 1000))
}

fn token(p: &GridPopup) -> u64 {
    p.model.page().unwrap().folder_token.unwrap()
}

fn entry(name: &str, is_folder: bool) -> Entry {
    Entry { name: OsString::from(name), is_folder }
}

fn listed(names: &[(&str, bool)], limited: bool) -> FolderContents {
    let entries = names.iter().map(|&(n, f)| entry(n, f)).collect();
    contents(Outcome::Listed { folder: r"C:\Docs".into(), entries, limited })
}

#[test]
fn entries_become_tiles_that_open_folders_in_explorer_and_files_in_their_app() {
    let FolderContents::Loaded { items, limited } = listed(&[("Sub", true), ("a.txt", false)], false) else {
        panic!("listed")
    };
    let sub = Slot::Folder { path: r"C:\Docs\Sub".into(), label: Some("Sub".into()), open: FolderOpen::Explorer };
    let file = Slot::App { path: r"C:\Docs\a.txt".into(), label: Some("a.txt".into()) };
    assert_eq!((items, limited), (vec![sub, file], false));
    assert_eq!(contents(Outcome::Unavailable), FolderContents::Unavailable);
    // A drive root joins without a doubled separator.
    let at_root = Outcome::Listed { folder: r"C:\".into(), entries: vec![entry("x", false)], limited: true };
    let FolderContents::Loaded { items, limited: true } = contents(at_root) else { panic!("limited") };
    assert!(matches!(&items[0], Slot::App { path, .. } if path == r"C:\x"));
}

#[test]
fn shortcuts_drop_the_extension_explorer_hides() {
    assert_eq!(file_label("Notes.lnk"), "Notes");
    assert_eq!(file_label("Site.URL"), "Site");
    assert_eq!(file_label("report.pdf"), "report.pdf");
    assert_eq!(file_label(".lnk"), ".lnk", "nothing but the extension keeps it");
    assert_eq!(file_label("lnk"), "lnk");
    assert_eq!(file_label("日本.lnk"), "日本");
    assert_eq!(file_label("é.txt"), "é.txt", "a cut inside a character keeps the name");
}

#[test]
fn a_folder_page_opens_on_its_placeholder_and_explorer_action() {
    let p = root();
    let m = px();
    assert_eq!(p.items, vec![None], "one cell for the placeholder");
    assert_eq!((p.layout.header, p.layout.footer), (m.list_row, m.list_row));
    let (row, _) = p.layout.foot(&m).unwrap();
    assert_eq!((row.top, row.bottom), (p.layout.viewport.bottom, p.layout.viewport.bottom + m.list_row));
    assert_eq!(p.layout.size.1, row.bottom + m.flyout_pad);
    assert_eq!(p.at(), Some(EXPLORER), "the only control focuses first");
    assert_eq!(status(&p), (Some(LOADING), None));
    assert_eq!(p.wants_scan(), Some((token(&p), r"C:\Docs".into())));
    // A grid's own page has neither the row nor a listing.
    let grid = Grid { name: "G".into(), placement: Placement::NextToStart, columns: 2, rows: 1, slots: vec![] };
    let g = GridPopup::new(0, &grid, &m, (1000, 1000));
    assert!(g.layout.foot(&m).is_none() && g.wants_scan().is_none() && status(&g) == (None, None));
}

#[test]
fn the_explorer_row_is_hit_and_opens_the_folder() {
    let mut p = root();
    let m = px();
    let (_, face) = p.layout.foot(&m).unwrap();
    assert!(p.layout.hit_foot(&m, POINT { x: face.left, y: face.top }));
    assert!(!p.layout.hit_foot(&m, POINT { x: face.left, y: face.top - 1 }));
    let open = Slot::Folder { path: r"C:\Docs".into(), label: None, open: FolderOpen::Explorer };
    assert_eq!(p.act(&m, EXPLORER), (Some(open), false));
}

#[test]
fn a_result_replaces_the_placeholder_and_the_first_entry_takes_focus() {
    let mut p = root();
    let epoch = p.epoch;
    assert!(p.list(&px(), token(&p), listed(&[("Sub", true), ("a.txt", false), ("b.lnk", false)], false)));
    assert_eq!(p.items.len(), 3);
    let sources: Vec<_> = p.items.iter().map(|i| i.as_ref().unwrap().source.clone()).collect();
    let expect = [Source::Entry { folder: true }, Source::Entry { folder: false }, Source::Entry { folder: false }];
    assert_eq!(sources, expect, "stock icons only: nothing is looked up for an entry");
    assert_eq!(p.items[2].as_ref().unwrap().label, "b");
    assert_eq!(p.at(), Some(0));
    assert_ne!(p.epoch, epoch, "icon lookups for the placeholder are dropped");
    assert_eq!(status(&p), (None, None));
    assert!(p.wants_scan().is_none(), "listed once; reopen to refresh");
    // An entry opens; a subfolder in Explorer rather than as another page.
    let (slot, page) = p.act(&px(), 0);
    assert!(matches!(slot, Some(Slot::Folder { open: FolderOpen::Explorer, .. })) && !page);
}

#[test]
fn a_key_used_while_loading_keeps_its_focus_when_the_result_comes() {
    let mut p = root();
    p.navigate(Move::Down);
    assert_eq!(p.at(), Some(EXPLORER));
    assert!(p.list(&px(), token(&p), listed(&[("a", false)], false)));
    assert_eq!(p.at(), Some(EXPLORER));
    assert_eq!(p.navigate(Move::Up).new, Some(0));
    assert_eq!(p.navigate(Move::Next).new, Some(EXPLORER));
}

#[test]
fn keys_used_before_the_folder_page_opened_leave_focus_to_its_first_entry() {
    let docs = Slot::Folder { path: r"C:\Docs".into(), label: None, open: FolderOpen::Contents };
    let app = Slot::App { path: r"C:.exe".into(), label: None };
    let grid =
        Grid { name: "G".into(), placement: Placement::NextToStart, columns: 2, rows: 1, slots: vec![docs, app] };
    let mut g = GridPopup::new(0, &grid, &px(), (1000, 1000));
    g.navigate(Move::Right);
    g.navigate(Move::Left);
    assert_eq!(g.act(&px(), 0), (None, true), "Enter on the folder tile");
    assert_eq!(g.at(), Some(BACK), "Back while it loads");
    assert!(g.list(&px(), token(&g), listed(&[("a", false), ("b", false)], false)));
    assert_eq!((g.at(), g.ring), (Some(0), true), "the ring a key showed moves to the first entry");
    // A key on the loading page keeps its focus; the next page opened forgets it.
    g.act(&px(), BACK);
    g.act(&px(), 0);
    g.navigate(Move::Down);
    let held = g.at();
    assert!(g.list(&px(), token(&g), listed(&[("a", false)], false)));
    assert_eq!(g.at(), held);
    g.act(&px(), BACK);
    g.act(&px(), 0);
    assert!(g.list(&px(), token(&g), listed(&[("a", false)], false)));
    assert_eq!(g.at(), Some(0));
}

#[test]
fn empty_unavailable_and_capped_folders_say_so_and_keep_the_explorer_action() {
    let cases = [
        (listed(&[], false), (Some(EMPTY), None)),
        (FolderContents::Unavailable, (Some(UNAVAILABLE), None)),
        (listed(&[], true), (Some(LIMITED), None)),
        (listed(&[("a", false)], true), (None, Some(LIMITED))),
    ];
    for (contents, said) in cases {
        let mut p = root();
        assert!(p.list(&px(), token(&p), contents));
        assert_eq!(status(&p), said);
        assert!(p.layout.foot(&px()).is_some());
        assert_eq!(p.at(), Some(if said.0.is_some() { EXPLORER } else { 0 }));
    }
}

#[test]
fn a_result_for_another_page_is_dropped() {
    let mut p = root();
    let stale = token(&p) + 1;
    assert!(!p.list(&px(), stale, FolderContents::Unavailable));
    assert_eq!(status(&p), (Some(LOADING), None));
    // From a grid tile: Back leaves the folder page, and its result no longer applies.
    let docs = Slot::Folder { path: r"C:\Docs".into(), label: None, open: FolderOpen::Contents };
    let grid = Grid { name: "G".into(), placement: Placement::NextToStart, columns: 2, rows: 1, slots: vec![docs] };
    let mut g = GridPopup::new(0, &grid, &px(), (1000, 1000));
    assert_eq!(g.act(&px(), 0), (None, true));
    let folder = token(&g);
    assert_eq!(g.at(), Some(BACK));
    assert_eq!(g.act(&px(), BACK), (None, true));
    assert!(!g.list(&px(), folder, FolderContents::Unavailable));
    assert!(g.layout.foot(&px()).is_none() && g.wants_scan().is_none());
}

#[test]
fn leaving_a_folder_page_drops_its_listing() {
    let docs = Slot::Folder { path: r"Z:\nowhere".into(), label: None, open: FolderOpen::Contents };
    let grid = Grid { name: "G".into(), placement: Placement::NextToStart, columns: 2, rows: 1, slots: vec![docs] };
    let mut g = GridPopup::new(0, &grid, &px(), (1000, 1000));
    g.act(&px(), 0);
    let (t, path) = g.wants_scan().unwrap();
    // No window: the worker's notice goes nowhere, and dropping the scan cancels it.
    g.scan = Some((t, Scan::spawn(HWND::default(), t, path).unwrap()));
    assert!(g.wants_scan().is_none(), "one listing per page");
    g.act(&px(), BACK);
    assert!(g.scan.is_none());
}
