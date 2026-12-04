use std::path::PathBuf;

use super::*;
use windows::Win32::System::WindowsProgramming::{DRIVE_CDROM, DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_REMOVABLE};

const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY.0;
const REPARSE: u32 = FILE_ATTRIBUTE_REPARSE_POINT.0;
const FILE: u32 = 0x80;

#[test]
fn unc_and_relative_paths_do_not_query_the_drive_map() {
    let no_drive = |_| panic!("no drive should be queried");
    for path in [
        r"\\server\share\app.exe ",
        "//server/share/app.exe",
        r"\\?\UNC\server\share\app.exe",
        r"\\.\UNC\server\share\app.exe",
    ] {
        assert_eq!(classify(path, no_drive), Kind::Network, "{path}");
    }
    for path in [
        r".\notepad.exe",
        r"\notepad.exe",
        r"UNC\server\share",
        "notepad.exe",
        r"\\?\Volume{1234}\app.exe",
        r"\\?\GLOBALROOT\Device\HarddiskVolume1\app.exe",
        "C:\0\\app.exe",
    ] {
        assert_eq!(classify(path, no_drive), Kind::Other, "{path}");
    }
}

#[test]
fn ambiguous_extended_paths_are_rejected_before_drive_lookup() {
    for path in [
        r"\\?\C:\Windows\..\..\UNC\server\share",
        r"\\?\C:\Windows\..",
        r"\\?\C:/Windows/app.exe",
        "//?/C:/../../UNC/server/share",
        r"//?\C:\Windows\app.exe",
        r"\\?/C:\Windows\app.exe",
    ] {
        assert_eq!(classify(path, |_| panic!("no drive should be queried")), Kind::Other, "{path}");
    }
}

#[test]
fn only_mapped_fixed_drives_allow_extraction() {
    let mut map = DriveMap { letters: 0b11101100 | (1 << 25), ..Default::default() };
    map.types[2] = DRIVE_FIXED as u8;
    map.types[3] = DRIVE_UNKNOWN as u8;
    map.types[4] = DRIVE_FIXED as u8; // No map bit set.
    map.types[5] = DRIVE_REMOVABLE as u8;
    map.types[6] = DRIVE_CDROM as u8;
    map.types[7] = DRIVE_RAMDISK as u8;
    map.types[25] = DRIVE_REMOTE as u8;
    let kind = |path| classify(path, |index| map.drive_type(index, |_| panic!("not a SUBST drive")));
    for path in [r"C:\app.exe", r"C:\", r"\\?\C:\app.exe", r"\\?\C:\", "c:/app.exe"] {
        assert_eq!(kind(path), Kind::Fixed, "{path}");
    }
    for path in [r"Z:\app.exe", r"\\?\z:\app.exe", "Z:app.exe"] {
        assert_eq!(kind(path), Kind::Network, "{path}");
    }
    for path in ["C:app.exe", r"\\.\C:\app.exe", r"D:\", r"E:\", r"F:\", r"G:\", r"H:\"] {
        assert_eq!(kind(path), Kind::Other, "{path}");
    }
}

#[test]
fn subst_accepts_only_one_mapping_to_a_fixed_drive() {
    let mut map = DriveMap { letters: 0b111100, ..Default::default() };
    map.types[2] = DRIVE_FIXED as u8;
    map.types[3] = DOSDEVICE_DRIVE_CALCULATE as u8;
    map.types[4] = DRIVE_REMOTE as u8;
    map.types[5] = DOSDEVICE_DRIVE_CALCULATE as u8;

    let mapped_to = |target: &str| {
        let target: Vec<u16> = target.encode_utf16().collect();
        map.drive_type(3, |index| {
            assert_eq!(index, 3);
            subst_target(&target)
        })
    };
    assert_eq!(mapped_to("\\??\\c:\\local\0\0"), DRIVE_FIXED);
    for target in [
        "\\??\\D:\\self\0\0",
        "\\??\\F:\\another-subst\0\0",
        "\\??\\E:\\remote\0\\??\\C:\\old-mapping\0\0",
        "\\??\\Z:\\unmapped\0\0",
        "\\??\\C:relative\0\0",
        "\\??\\UNC\\server\\share\0\0",
        "\\Device\\HarddiskVolume1\0\0",
        "",
    ] {
        assert_eq!(mapped_to(target), DRIVE_UNKNOWN, "{target:?}");
    }
}

#[test]
fn direct_fixed_paths_reject_subst_even_when_it_targets_a_fixed_drive() {
    let mut map = DriveMap { letters: 0b1100, ..Default::default() };
    map.types[2] = DRIVE_FIXED as u8;
    map.types[3] = DOSDEVICE_DRIVE_CALCULATE as u8;
    assert_eq!(map.drive_type(3, |_| Some(2)), DRIVE_FIXED);
    assert!(!is_direct_fixed_with(r"D:\folder", || map));

    let mut map = DriveMap { letters: 0b100, ..Default::default() };
    map.types[2] = DRIVE_FIXED as u8;
    assert!(is_direct_fixed_with(r"C:\folder", || map));
}

#[test]
fn only_unambiguous_names_are_bare() {
    for path in ["notepad.exe", "my app.exe", ".app"] {
        assert!(is_bare(path), "{path}");
    }
    for path in [
        "",
        ".",
        "..",
        "notepad.exe ",
        "notepad.exe.",
        "bad\0.exe",
        "*.exe",
        "C:notepad.exe",
        r"folder\notepad.exe",
        "folder/notepad.exe",
        r"notepad.exe\",
    ] {
        assert!(!is_bare(path), "{path}");
    }
}

#[test]
fn ambiguous_components_are_rejected_before_file_probes() {
    for path in [r"C:\dir.\app.exe", r"C:\dir \app.exe", r"C:\dir\app.exe.", r"C:\dir\app.exe "] {
        assert_eq!(prefixes(path), None, "{path}");
        assert!(!is_plain_file_with(path, |_| DRIVE_FIXED, |_| panic!("no file probe"), |_| None), "{path}");
    }
}

#[test]
fn path_candidates_allow_an_app_execution_alias_only_as_the_leaf() {
    let path = r"C:\bin\app.exe";
    let file = |p: &str| if p == path { FILE } else { DIR };
    let fixed = |_| DRIVE_FIXED;
    assert!(is_plain_file_with(path, fixed, file, |_| panic!("no reparse tag lookup for a plain file")));
    assert!(is_plain_file_with(
        path,
        fixed,
        |p| if p == path { REPARSE | FILE } else { DIR },
        |p| {
            assert_eq!(p, path);
            Some(IO_REPARSE_TAG_APPEXECLINK)
        }
    ));
    for tag in [None, Some(0xA000_000C)] {
        assert!(!is_plain_file_with(path, fixed, |p| if p == path { REPARSE | FILE } else { DIR }, |_| tag));
    }
    assert!(!is_plain_file_with(
        path,
        fixed,
        |p| {
            assert_eq!(p, r"C:\bin");
            REPARSE | DIR
        },
        |_| panic!("no tag lookup for a parent reparse point")
    ));
}

#[test]
fn is_plain_file_checks_existing_files_and_rejects_directories() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(is_plain_file(&dir.join("Cargo.toml")));
    assert!(!is_plain_file(dir));
}

#[test]
fn resolve_skips_network_cwd_and_path_entries_before_probing_files() {
    use super::super::resolve_with;

    let drive_type = |index| match index {
        2 => DRIVE_FIXED,
        25 => DRIVE_REMOTE,
        _ => panic!("unexpected drive"),
    };
    let is_candidate = |path: &Path| {
        is_plain_file_with(
            path.to_str().unwrap(),
            drive_type,
            |p| match p {
                r"C:\bin" => DIR,
                r"C:\bin\app.exe" => FILE,
                _ => panic!("unexpected file probe for {p}"),
            },
            |_| None,
        )
    };
    for (cwd, network_path) in [(r"Z:\cwd", r"\\server\share\bin"), (r"\\server\share\cwd", r"Z:\bin")] {
        let search = || (Some(PathBuf::from(cwd)), Some(std::env::join_paths([network_path, r"C:\bin"]).unwrap()));
        assert_eq!(resolve_with("app.exe", search, is_candidate), PathBuf::from(r"C:\bin\app.exe"));
        let network_only = || (Some(PathBuf::from(cwd)), Some(std::env::join_paths([network_path]).unwrap()));
        assert_eq!(resolve_with("app.exe", network_only, is_candidate), PathBuf::from("app.exe"));
    }
    for path in ["app.exe ", "app.exe."] {
        assert_eq!(resolve_with(path, || panic!("no search for an ambiguous name"), is_candidate), PathBuf::from(path));
    }
}
