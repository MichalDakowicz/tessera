//! Run with `cargo test --release -p tessera profile_start_scan -- --ignored --nocapture`.
//! Set TESSERA_PROFILE_PATHS to a Windows path list to override the configured index roots.

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

use super::super::start_search::{scan_apps, scan_files, search};
use super::shortcut_names::{absolute_display_name, ShortcutNames};
use super::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};

#[derive(Clone, Copy)]
pub(super) enum Phase {
    ShortcutProperties,
    LocalizedNames,
    AppsFolder,
}

thread_local! {
    static TIMINGS: Cell<[(Duration, usize); 3]> = const { Cell::new([(Duration::ZERO, 0); 3]) };
}

pub(super) struct Timing(Phase, Instant);

pub(super) fn measure(phase: Phase) -> Timing {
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

#[test]
#[ignore = "profiles the local Windows shell and configured search paths"]
fn profile_start_scan() {
    let cfg = crate::cfg::load_config().expect("read Start config");
    let paths = match std::env::var_os("TESSERA_PROFILE_PATHS") {
        Some(value) => std::env::split_paths(&value).map(|p| p.to_string_lossy().into_owned()).collect(),
        None if cfg.search.enabled => cfg.search.index_paths,
        None => vec![],
    };
    let cancel = AtomicBool::new(false);
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    println!("Scan timings in ms, with {} index roots", paths.len());
    for run in 1..=6 {
        TIMINGS.set([(Duration::ZERO, 0); 3]);
        let cpu = process_cpu();
        let start = Instant::now();
        let mut index = scan_apps(&cancel).unwrap();
        let walk = start.elapsed();
        let shortcuts: Vec<_> = index.iter().map(|entry| (entry.name.clone(), entry.path.clone())).collect();
        let files_start = Instant::now();
        let files = scan_files(paths.clone(), &cancel).unwrap();
        let files_time = files_start.elapsed();
        let (shortcut_count, file_count) = (shortcuts.len(), files.len());
        index.extend(files);
        let apps = super::scan(shortcuts, || false);
        let app_count = apps.len();
        index.extend(apps);
        let scan = start.elapsed();
        let cpu = process_cpu() - cpu;
        let search_start = Instant::now();
        std::hint::black_box(search(&index, "app", cfg.search.sort, 50));
        let rank = search_start.elapsed();
        let [properties, localized, apps] = TIMINGS.get();
        let mut hash = DefaultHasher::new();
        for entry in &index {
            (&entry.name, &entry.lname, &entry.path, entry.is_app, entry.mtime, entry.size).hash(&mut hash);
        }
        println!(
            "{run} total={:.2} cpu={:.2} shortcut_walk={:.2} properties={:.2} ({}) localized={:.2} ({}) \
             apps_folder={:.2} index_paths={:.2} rank={:.2} entries={shortcut_count}+{file_count}+{app_count} hash={:016x}",
            ms(scan), ms(cpu), ms(walk), ms(properties.0), properties.1, ms(localized.0), localized.1,
            ms(apps.0), ms(files_time), ms(rank), hash.finish()
        );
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
