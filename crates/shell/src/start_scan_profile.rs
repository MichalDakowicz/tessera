//! Run with `cargo test --release -p tessera profile_start_scan -- --ignored --nocapture`.
//! TESSERA_PROFILE_PATHS overrides the configured index roots with a Windows path list.
//! Set TESSERA_PROFILE_PRE_SECTIONS=1 to omit Recent and All icons for comparison.

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

use crate::{logo, pins, popover};

use super::super::start_search::{scan_apps, scan_files, search, Entry};
use super::super::{start_recent, start_user, start_user_pic};
use super::shortcut_names::{absolute_display_name, ShortcutNames};
use super::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};

#[path = "start_scan_home_profile.rs"]
mod home;

#[derive(Clone, Copy)]
pub(in super::super) enum Phase {
    ShortcutProperties,
    LocalizedNames,
    AppsFolder,
    RecentTargets,
    RecentIcons,
    RecentLoad,
    RecentGetPath,
    RecentResolve,
    RecentPath,
    RecentListing,
}

thread_local! {
    static TIMINGS: Cell<[(Duration, usize); 10]> = const { Cell::new([(Duration::ZERO, 0); 10]) };
}

pub(in super::super) struct Timing(Phase, Instant);

pub(in super::super) fn measure(phase: Phase) -> Timing {
    Timing(phase, Instant::now())
}

impl Drop for Timing {
    fn drop(&mut self) {
        let elapsed = self.1.elapsed();
        let mut timings = TIMINGS.get();
        let (time, count) = &mut timings[self.0 as usize];
        *time += elapsed;
        *count += 1;
        TIMINGS.set(timings);
    }
}

fn process_cpu() -> Duration {
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the current-process pseudohandle is valid and the four outputs are writable.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) }.unwrap();
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

struct Scan {
    index: Vec<Entry>,
    shortcuts: usize,
    recent_count: usize,
    picture: Option<Vec<u8>>,
}

fn scan(run: usize, paths: Vec<String>, recent_px: Option<i32>, avatar_px: Option<i32>) -> Scan {
    let cancel = AtomicBool::new(false);
    let cpu = process_cpu();
    let start = Instant::now();
    let recent = recent_px.map_or_else(Vec::new, |px| start_recent::read(&cancel, px));
    let recent_time = start.elapsed();
    let index_cpu = process_cpu();
    let walk_start = Instant::now();
    let mut index = scan_apps(&cancel).unwrap();
    let walk = walk_start.elapsed();
    let shortcuts = index.iter().map(|entry| (entry.name.clone(), entry.path.clone())).collect();
    let files_start = Instant::now();
    let files = scan_files(paths, &cancel).unwrap();
    let files_time = files_start.elapsed();
    let (shortcut_count, file_count) = (index.len(), files.len());
    index.extend(files);
    let apps = super::scan(shortcuts, || false);
    let app_count = apps.len();
    index.extend(apps);
    let picture_cpu = process_cpu();
    let picture_start = Instant::now();
    let picture = avatar_px.and_then(|px| start_user_pic::read(px, || false));
    let picture_time = picture_start.elapsed();
    let elapsed = start.elapsed();
    let end_cpu = process_cpu();
    let [properties, localized, apps, targets, icons, load, get_path, resolve, checks, listing] = TIMINGS.get();

    let mut index_hash = DefaultHasher::new();
    for entry in &index {
        (&entry.name, &entry.lname, &entry.path, entry.is_app, entry.mtime, entry.size).hash(&mut index_hash);
    }
    let mut recent_hash = DefaultHasher::new();
    for item in &recent {
        (&item.name, &item.path, item.icon.is_some()).hash(&mut recent_hash);
    }
    println!(
        "{run} scan={:.2} cpu={:.2} index_cpu={:.2} shortcut_walk={:.2} properties={:.2} ({}) localized={:.2} ({}) \
         apps_folder={:.2} index_paths={:.2} entries={shortcut_count}+{file_count}+{app_count} hash={:016x}",
        ms(elapsed),
        ms(end_cpu - cpu),
        ms(picture_cpu - index_cpu),
        ms(walk),
        ms(properties.0),
        properties.1,
        ms(localized.0),
        localized.1,
        ms(apps.0),
        ms(files_time),
        index_hash.finish()
    );
    println!(
        "  recent={:.2} cpu={:.2} listing={:.3} targets={:.2} load={:.3} ({}) get_path={:.3} ({}) resolve={:.3} ({}) \
         local_checks={:.2} ({}) icons={:.2} entries={} hash={:016x} picture={:.2} cpu={:.2} bytes={}",
        ms(recent_time),
        ms(index_cpu - cpu),
        ms(listing.0),
        ms(targets.0),
        ms(load.0),
        load.1,
        ms(get_path.0),
        get_path.1,
        ms(resolve.0),
        resolve.1,
        ms(checks.0),
        checks.1,
        ms(icons.0),
        recent.len(),
        recent_hash.finish(),
        ms(picture_time),
        ms(end_cpu - picture_cpu),
        picture.as_ref().map_or(0, Vec::len)
    );
    Scan { index, shortcuts: shortcut_count, recent_count: recent.len(), picture }
}

#[test]
#[ignore = "profiles the local Windows shell and configured search paths"]
fn profile_start_scan() {
    let cfg = crate::cfg::load_config().expect("read Start config");
    let paths = match std::env::var_os("TESSERA_PROFILE_PATHS") {
        Some(value) => std::env::split_paths(&value).map(|p| p.to_string_lossy().into_owned()).collect(),
        None if cfg.search.enabled => cfg.search.index_paths.clone(),
        None => vec![],
    };
    let sections = std::env::var_os("TESSERA_PROFILE_PRE_SECTIONS").is_none();
    let recent_on = sections && start_recent::tracking();
    // Profile the configured Start view at 125% DPI. No window is created.
    let style = popover::Px::new(&tessera_core::def(&cfg.theme.popover_style).metrics, 120);
    let recent_px = recent_on.then_some(style.row_icon);
    let avatar_px = cfg.start.show_account.then_some(style.avatar);
    // SAFETY: the test owns this COM apartment and starts GDI+ before any icon work. GDI+ and
    // resident pin setup are outside the measured interval, as they are for a Start open.
    let pins = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok().unwrap();
        logo::startup();
        pins::build_start_tiles(&cfg)
    };
    println!(
        "Timings in ms, roots={}, All={sections}, Recent={recent_on}, account={}",
        paths.len(),
        avatar_px.is_some()
    );
    for run in 1..=6 {
        let paths = paths.clone();
        let result = std::thread::spawn(move || scan(run, paths, recent_px, avatar_px)).join().unwrap();

        let account_cpu = process_cpu();
        if let Some(px) = avatar_px {
            // SAFETY: the test owns GDI+. A null font measures using the stock font.
            unsafe {
                std::hint::black_box(start_user::load(Default::default()));
                std::hint::black_box(result.picture.as_deref().and_then(|bytes| logo::circle_from_bytes(bytes, px)));
            }
        }
        let home_cpu = process_cpu();
        let home_start = Instant::now();
        // SAFETY: the COM apartment, pins and GDI+ remain live.
        let (tiles, rows) = unsafe { home::load(&style, &pins, &result, recent_on, sections) };
        let end_cpu = process_cpu();
        let home_time = home_start.elapsed();
        let search_start = Instant::now();
        std::hint::black_box(search(&result.index, "app", cfg.search.sort, 50));
        println!(
            "  home={:.2} cpu={:.2} tiles={tiles} all_rows={rows} account_cpu={:.2} rank={:.2}",
            ms(home_time),
            ms(end_cpu - home_cpu),
            ms(home_cpu - account_cpu),
            ms(search_start.elapsed())
        );
    }
    // SAFETY: all measured resources are gone and these calls match the startup above.
    unsafe {
        pins::free_pins(pins);
        logo::shutdown();
        CoUninitialize();
    }
}

#[test]
#[ignore = "compares name lookups against the local Windows shell"]
fn shortcut_display_names_match_full_paths() {
    let shortcuts = scan_apps(&AtomicBool::new(false)).unwrap();
    // SAFETY: this test owns the COM apartment and drops the folder binding before uninitializing.
    let mismatches = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok().unwrap();
        let mismatches = {
            let mut names = ShortcutNames::default();
            shortcuts
                .iter()
                .filter(|entry| entry.path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("lnk")))
                .filter(|entry| names.get(&entry.path) != absolute_display_name(&entry.path))
                .count()
        };
        CoUninitialize();
        mismatches
    };
    assert_eq!(mismatches, 0);
}
