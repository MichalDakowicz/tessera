//! Applying the Start scan's batches (see `start_scan`) to the open menu: index entries, the
//! recent files, the All list rebuilt over the grown index, and the account picture handed back
//! to be decoded. The selection keeps the meaning of the view it belongs to.

use super::start_home::{Home, Line, Slot};
use super::*;

/// Whether `hwnd` is settled enough to apply queued scan batches.
fn can_apply(hwnd: HWND) -> bool {
    !popover::motion::running(hwnd)
}

/// The worker can keep scanning during the slide. Leave its batches queued until the UI
/// thread can apply them, decode the account picture and repaint without delaying a tick.
pub(super) unsafe fn apply_ready(hwnd: HWND) {
    if !can_apply(hwnd) {
        return;
    }
    let (got, picture) = take(hwnd);
    if let Some(bytes) = picture {
        start_user::set_picture(hwnd, &bytes);
    }
    if got {
        start_activate::recompute(hwnd, false);
    }
}

/// Take the scan batches the worker posted. Returns whether the index or recent files changed,
/// and the account picture bytes if the worker posted them (decoded by the caller outside these
/// borrows).
unsafe fn take(hwnd: HWND) -> (bool, Option<Vec<u8>>) {
    let Some(edit) = menu_edit(hwnd) else { return (false, None) };
    let searching = is_searching(edit);
    let c = client_rect(hwnd);
    STATE.with(|s| {
        let s = s.borrow();
        let m = metrics(&s);
        let pins = s.start_tiles.len();
        START.with(|st| {
            let mut st = st.borrow_mut();
            let Some(st) = st.as_mut().filter(|st| st.win == hwnd && !st.closing) else { return (false, None) };
            let (mut index, mut picture) = (Vec::new(), None);
            for batch in start_scan::drain(&st.scan) {
                match batch.picture {
                    Some(bytes) => picture = Some(bytes),
                    None => index.push(batch),
                }
            }
            if index.is_empty() {
                return (false, picture);
            }
            let before = start_home::of(st, pins, &c, &m);
            let old = std::mem::take(&mut st.all);
            for batch in index {
                st.index.extend(batch.entries);
                if let Some(recent) = batch.recent {
                    st.recent = recent;
                    st.recent_ready = true;
                }
                st.scanning = !batch.done;
            }
            st.all = start_all::lines(&st.index);
            let after = start_home::of(st, pins, &c, &m);
            st.sel = next_sel(searching, st.sel, (&before, &old), (&after, &st.all));
            st.hover = None;
            st.scroll = st.scroll.clamp(0, after.max_scroll());
            (true, picture)
        })
    })
}

/// The selection once the home view grew from `before` to `after` (each with its All lines).
/// While searching it is a result row, which `recompute` keeps, so it is left alone. On the
/// home view a selected app follows itself into the new list; any other slot stays while it
/// still exists.
fn next_sel(searching: bool, sel: Option<usize>, before: (&Home, &[Line]), after: (&Home, &[Line])) -> Option<usize> {
    if searching {
        return sel;
    }
    let app = sel.and_then(|i| match before.0.slot(i) {
        Some(Slot::Line(j)) => before.1.get(j).copied(),
        _ => None,
    });
    match app {
        Some(app) => after.1.iter().position(|&l| l == app).map(|j| after.0.index(Slot::Line(j))),
        None => sel.filter(|&i| i < after.0.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::start_home::Counts;
    use super::super::start_layout::tests::{sample, CLIENT};
    use super::*;

    fn home(recent: usize, lines: usize) -> Home {
        Home::new(&CLIENT, &sample(), Counts { pins: 3, expanded: false, recent, lines, more_w: 80, rec_on: true })
    }

    #[test]
    fn a_home_app_selection_follows_its_app() {
        let (l, a) = (Line::Letter, Line::App);
        let old = [l('B'), a(0)];
        let new = [l('A'), a(1), l('B'), a(0)];
        let (before, after) = (home(0, old.len()), home(2, new.len()));
        let sel = before.index(Slot::Line(1));
        let got = next_sel(false, Some(sel), (&before, &old), (&after, &new));
        assert_eq!(got.and_then(|i| after.slot(i)), Some(Slot::Line(3)));
    }

    #[test]
    fn a_search_selection_is_never_read_as_a_home_slot() {
        let (l, a) = (Line::Letter, Line::App);
        let old = [l('B'), a(0)];
        let new = [l('A'), a(1), l('B'), a(0)];
        let (before, after) = (home(0, old.len()), home(2, new.len()));
        // Result row 4 would be All line 1 on the home view.
        let row = before.index(Slot::Line(1));
        assert_eq!(next_sel(true, Some(row), (&before, &old), (&after, &new)), Some(row));
        assert_eq!(next_sel(true, Some(40), (&before, &old), (&after, &new)), Some(40), "results may outnumber slots");
    }

    #[test]
    fn apply_ready_gate_waits_for_this_windows_animation_only() {
        let start = HWND(0x10 as *mut c_void);
        let other = HWND(0x20 as *mut c_void);
        assert!(can_apply(start));
        {
            let _other_run = popover::motion::TestRun::open(other);
            assert!(can_apply(start), "another popover animating does not block Start");
            let _start_run = popover::motion::TestRun::open(start);
            assert!(!can_apply(start), "batches wait while Start's own slide runs");
        }
        assert!(can_apply(start), "batches apply once the slide ends");
    }

    #[test]
    fn other_home_slots_stay_while_they_exist() {
        let (before, after) = (home(0, 0), home(0, 0));
        assert_eq!(next_sel(false, Some(1), (&before, &[]), (&after, &[])), Some(1));
        assert_eq!(next_sel(false, Some(99), (&before, &[]), (&after, &[])), None);
    }
}
