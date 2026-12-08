use super::*;
use tessera_core::Placement;

fn grid(slots: Vec<Slot>) -> Grid {
    Grid { name: "grid".into(), placement: Placement::NextToStart, columns: 0, rows: 0, slots }
}
fn app() -> Slot {
    Slot::App { path: "app".into(), label: None }
}
fn folder() -> Slot {
    Slot::Folder { path: "folder".into(), label: None, open: Default::default() }
}

#[test]
fn grid_keeps_holes_and_normalizes_dimensions() {
    let model = Model::open_grid(&grid(vec![Slot::Empty, app(), folder()]));
    let page = model.page().unwrap();
    assert_eq!((page.columns, page.rows, page.focus), (1, 1, Some(Focus::Tile(1))));
    assert_eq!(page.slots.len(), 3);
    let mut huge = grid(vec![app()]);
    huge.columns = 255;
    huge.rows = 255;
    assert_eq!(Model::open_grid(&huge).page().unwrap().slots.len(), 1);
}

#[test]
fn activation_and_back_preserve_parent() {
    let group = Slot::Group {
        label: "group".into(),
        items: vec![Slot::Empty, app(), Slot::Group { label: "nested".into(), items: vec![] }],
    };
    let mut model = Model::open_grid(&grid(vec![group, folder()]));
    model.page_mut().unwrap().focus = Some(Focus::Tile(1));
    model.page_mut().unwrap().scroll = 42;
    assert_eq!(model.activate(Focus::Tile(0)), Activation::PageChanged);
    assert_eq!(model.activate(Focus::Tile(2)), Activation::None);
    assert_eq!(model.activate(Focus::Tile(1)), Activation::Launch(app()));
    assert!(model.back());
    // A click on the group leaves the keyboard focus where it was.
    assert_eq!((model.page().unwrap().focus, model.page().unwrap().scroll), (Some(Focus::Tile(1)), 42));
    assert_eq!(model.activate(Focus::Tile(1)), Activation::Launch(folder()));
    assert!(!model.back());
}

#[test]
fn a_page_with_no_focus_gets_the_group_it_opened_back() {
    let group = Slot::Group { label: "group".into(), items: vec![app()] };
    let mut model = Model::open_grid(&grid(vec![folder(), group]));
    model.page_mut().unwrap().focus = None;
    assert_eq!(model.activate(Focus::Tile(1)), Activation::PageChanged);
    assert!(model.back());
    assert_eq!(model.page().unwrap().focus, Some(Focus::Tile(1)));
}

#[test]
fn folder_states_and_removed_selection() {
    let mut model = Model::open_grid(&grid(vec![]));
    let token = model.open_folder("folder".into(), "path".into(), true, None);
    assert_eq!(model.page().unwrap().focus, Some(Focus::Back));
    assert_eq!(model.activate(Focus::Explorer), Activation::OpenExplorer("path".into()));
    model.set_folder_contents(token, FolderContents::Loaded { items: vec![app()], limited: true });
    model.page_mut().unwrap().focus = Some(Focus::Tile(0));
    model.set_folder_contents(token, FolderContents::Unavailable);
    assert_eq!(model.page().unwrap().focus, Some(Focus::Explorer));
    assert_eq!(model.activate(Focus::Tile(0)), Activation::None);
    assert!(model.back());
    assert_eq!(model.page().unwrap().focus, None);
    model.close();
    assert!(model.page().is_none());
    assert!(!model.back());
}

#[test]
fn stale_folder_results_are_ignored() {
    let mut model = Model::open_grid(&grid(vec![]));
    let a = model.open_folder("a".into(), "a".into(), true, None);
    assert!(model.back());
    let b = model.open_folder("b".into(), "b".into(), true, None);
    assert!(!model.set_folder_contents(a, FolderContents::Unavailable));
    assert!(matches!(model.page().unwrap().kind, PageKind::Folder { contents: FolderContents::Loading, .. }));
    model.close();
    let c = model.open_folder("c".into(), "c".into(), false, None);
    assert!(a < b && b < c);
    assert!(!model.set_folder_contents(b, FolderContents::Unavailable));
    assert!(model.set_folder_contents(c, FolderContents::Unavailable));
}

#[test]
fn extent_and_actionable_respect_slots() {
    let model = Model::open_grid(&grid(vec![app(), Slot::Empty, folder(), Slot::Empty]));
    let page = model.page().unwrap();
    assert_eq!(page.extent(), 3);
    assert!(page.actionable(0));
    assert!(!page.actionable(1));
    assert!(!page.actionable(4));
    assert_eq!(Model::open_grid(&grid(vec![Slot::Empty])).page().unwrap().extent(), 0);
}

#[test]
fn folder_back_restores_source_tile() {
    let mut model = Model::open_grid(&grid(vec![app(), folder()]));
    model.open_folder("folder".into(), "path".into(), true, Some(1));
    assert!(model.back());
    assert_eq!(model.page().unwrap().focus, Some(Focus::Tile(1)));
}

#[test]
fn group_columns_follow_item_count_up_to_four() {
    for (count, columns) in [(1, 1), (3, 3), (4, 4), (7, 4)] {
        let group = Slot::Group { label: "group".into(), items: vec![app(); count] };
        let mut model = Model::open_grid(&grid(vec![group]));
        assert_eq!(model.activate(Focus::Tile(0)), Activation::PageChanged);
        assert_eq!(model.page().unwrap().columns, columns);
    }
}

fn contents(path: &str, label: Option<&str>) -> Slot {
    Slot::Folder { path: path.into(), label: label.map(Into::into), open: tessera_core::FolderOpen::Contents }
}

#[test]
fn a_contents_folder_tile_opens_its_page_and_an_explorer_folder_launches() {
    let tiles = vec![folder(), contents(r"C:\Users\me\Docs", None), contents(r"C:\Data", Some("Work"))];
    let mut model = Model::open_grid(&grid(tiles));
    assert_eq!(model.activate(Focus::Tile(0)), Activation::Launch(folder()), "the default opens in Explorer");
    model.page_mut().unwrap().focus = Some(Focus::Tile(0));
    assert_eq!(model.activate(Focus::Tile(1)), Activation::PageChanged);
    let page = model.page().unwrap();
    assert_eq!(page.label, "Docs");
    assert_eq!(page.focus, Some(Focus::Back));
    assert!(
        matches!(&page.kind, PageKind::Folder { path, contents: FolderContents::Loading } if path == r"C:\Users\me\Docs")
    );
    assert!(model.back());
    assert_eq!(model.page().unwrap().focus, Some(Focus::Tile(0)), "a click keeps the keyboard focus");
    model.activate(Focus::Tile(2));
    assert_eq!(model.page().unwrap().label, "Work");
}

#[test]
fn a_contents_folder_in_a_group_page_opens_under_back_but_not_inside_a_folder_page() {
    let group = Slot::Group { label: "group".into(), items: vec![contents(r"C:\D", None)] };
    let mut model = Model::open_grid(&grid(vec![group]));
    model.activate(Focus::Tile(0));
    assert_eq!(model.activate(Focus::Tile(0)), Activation::PageChanged);
    let token = model.open_folder("x".into(), "x".into(), true, None);
    model.set_folder_contents(token, FolderContents::Loaded { items: vec![contents(r"C:\D\E", None)], limited: false });
    // An entry of a folder page opens, with no recursive page.
    assert_eq!(model.activate(Focus::Tile(0)), Activation::Launch(contents(r"C:\D\E", None)));
}

#[test]
fn a_root_folder_page_has_no_back_and_focuses_explorer() {
    let model = Model::open_root_folder("Docs".into(), r"C:\Docs".into());
    assert!(!model.has_back());
    let page = model.page().unwrap();
    assert_eq!((page.label.as_str(), page.focus), ("Docs", Some(Focus::Explorer)));
    assert!(matches!(&page.kind, PageKind::Folder { path, .. } if path == r"C:\Docs"));
}

#[test]
fn folder_labels_fall_back_to_the_last_component() {
    assert_eq!(folder_label(r"C:\Users\me\Docs", None), "Docs");
    assert_eq!(folder_label(r"C:\Users\me\Docs", Some("")), "Docs");
    assert_eq!(folder_label(r"C:\Docs", Some("Mine")), "Mine");
    assert_eq!(folder_label(r"C:\", None), r"C:\");
    assert!(contents_folder(&folder()).is_none());
    assert!(contents_folder(&app()).is_none());
}
