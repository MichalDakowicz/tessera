//! Unit tests for Start menu icon cache and path classification.

use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE};

use super::*;

/// A failed extraction must not count as an icon, or it hides the tile's stock fallback.
#[test]
fn failed_icons_do_not_draw() {
    // SAFETY: an invalid handle is neither scaled nor freed.
    assert!(!unsafe { Icon::from_hicon(HICON::default(), 32) }.is_drawable());
    assert!(!Icon(None).is_drawable());
    assert!(Icon(None).fits(32), "nothing to resize");
}

#[test]
fn trimming_evicts_rows_but_never_tiles() {
    let mut cache: Cache = Default::default();
    cache[Size::Tile as usize].insert("app".into(), Rc::new(Icon(None)));
    for i in 0..96 {
        cache[Size::Row as usize].insert(format!("row{i}"), Rc::new(Icon(None)));
    }
    trim(&mut cache, 1);
    assert!(cache[Size::Row as usize].is_empty());
    assert!(cache[Size::Tile as usize].contains_key("app"), "tiles stay while Start is open");
    cache[Size::Row as usize].insert("a".into(), Rc::new(Icon(None)));
    trim(&mut cache, 1);
    assert_eq!(cache[Size::Row as usize].len(), 1, "under the cap nothing goes");
}

/// Only a looked-up tile with no shell image takes the pin icon; one not looked up yet
/// waits for the loader, and a drawable one is left alone.
#[test]
fn only_empty_shell_images_take_the_pin_icon() {
    assert!(needs_fallback(Some(&Rc::new(Icon(None)))));
    assert!(!needs_fallback(None));
    let mut cache: Cache = Default::default();
    // SAFETY: no pin icon is valid, so nothing is scaled.
    unsafe { fill_tile_fallbacks(&mut cache, &[], 32) };
    assert!(cache[Size::Tile as usize].is_empty());
}

#[test]
fn rows_and_tiles_use_separate_caches() {
    let mut cache: Cache = Default::default();
    cache[Size::Row as usize].insert("apps/a.txt".into(), Rc::new(Icon(None)));
    assert!(!cache[Size::Tile as usize].contains_key("apps/a.txt"));
}

#[test]
fn network_paths_are_detected_without_touching_the_share() {
    let remote_z = |root: [u16; 4]| {
        if root == [u16::from(b'Z'), u16::from(b':'), u16::from(b'\\'), 0] {
            DRIVE_REMOTE
        } else {
            DRIVE_FIXED
        }
    };
    let no_drive = |_: [u16; 4]| panic!("UNC paths should not query GetDriveTypeW");

    // Plain and extended UNC paths.
    assert!(is_network_with(r"\\server\share\app.exe", no_drive));
    assert!(is_network_with("//server/share/app.lnk", no_drive));
    assert!(is_network_with(r"\\?\UNC\server\share\doc.txt", no_drive));
    assert!(is_network_with(r"\\?\unc\server\share\doc.txt", no_drive));
    assert!(is_network_with(r"\\.\UNC\server\share\doc.txt", no_drive));

    // Mapped network drives (plain, slash, drive-relative, extended).
    assert!(is_network_with(r"Z:\tools\app.exe", remote_z));
    assert!(is_network_with("z:/tools/app.lnk", remote_z));
    assert!(is_network_with("z:app.exe", remote_z));
    assert!(is_network_with(r"\\?\Z:\tools\app.exe", remote_z));
    assert!(is_network_with(r"\\.\z:\tools\app.exe", remote_z));

    // Local drives, device paths, relative and empty paths.
    assert!(!is_network_with(r"C:\ProgramData\Start Menu\App.lnk", remote_z));
    assert!(!is_network_with(r"\\?\C:\Windows\notepad.exe", remote_z));
    assert!(!is_network_with(r"\\?\Volume{1234}\app.exe", no_drive));
    assert!(!is_network_with(r"\\.\pipe\foo", no_drive));
    assert!(!is_network_with("notepad.exe", no_drive));
    assert!(!is_network_with("", no_drive));
}

#[test]
fn shortcuts_are_matched_by_extension_case_insensitively() {
    assert!(is_shortcut(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\App.lnk"));
    assert!(is_shortcut(r"C:\Users\me\Desktop\App.LNK"));
    assert!(is_shortcut(r"C:\Users\me\Desktop\App.Lnk"));
    assert!(!is_shortcut(r"C:\Windows\notepad.exe"));
    assert!(!is_shortcut(r"C:\Users\me\notes.lnk.txt"));
    assert!(!is_shortcut(r"C:\Users\me\lnk"));
    assert!(!is_shortcut(r"C:\Users\me\.lnk"));
    assert!(!is_shortcut(""));
}
