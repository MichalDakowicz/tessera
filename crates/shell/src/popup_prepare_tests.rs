//! Unit tests for `popup_prepare`: the row images made for a list popup.

use super::*;

#[test]
fn hidden_grid_rows_share_one_folder_bitmap() {
    let grid = Grid {
        name: "Adjacent".into(),
        placement: Placement::NextToStart,
        columns: 1,
        rows: 1,
        slots: vec![Slot::App { path: "first.exe".into(), label: None }],
    };
    let cfg = Config { grids: vec![grid; 3], ..Default::default() };
    STATE.with(|s| reload::install_config(&mut s.borrow_mut(), &cfg, true));
    // SAFETY: The icon is an owned copy used on this thread. GDI+ is left running, as shutting it
    // down could pull it from under another test.
    unsafe {
        logo::startup();
        let icon = CopyIcon(LoadIconW(None, IDI_APPLICATION).unwrap()).unwrap();
        STATE.with(|s| s.borrow_mut().grid_icon = Some(grid_projection::GridIcon::new(icon, 24)));
        let grids = popup_more::Grids { lead: vec![0, 1], trail: vec![2] };
        let content = prepare(0, &grids, &[], &[], 600);
        let images: Vec<_> = content.images.iter().map(|i| i.as_ref().expect("scaled folder icon")).collect();
        assert_eq!(images.len(), 3);
        assert!(images.iter().all(|i| Rc::ptr_eq(i, images[0])));
        assert_eq!(Rc::strong_count(images[0]), 3, "only the rows own it");
        drop(content);
        drop(STATE.with(|s| s.borrow_mut().grid_icon.take()));
    }
}
