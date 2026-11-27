//! Grouping open windows: under their pins, and by app for the rest.

use super::*;

/// Whether a window belongs to a pin: same exe, or same packaged-app id.
pub(crate) fn same_app(p: &Pin, w: &Win) -> bool {
    (!p.exe.is_empty() && p.exe == w.exe)
        || p.aumid.as_deref().zip(w.aumid.as_deref()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

pub(crate) fn pin_wins(s: &State, pin: usize) -> Vec<usize> {
    (0..s.wins.len()).filter(|&i| same_app(&s.pins[pin], &s.wins[i])).collect()
}

pub(crate) fn pinned_exe(s: &State, w: &Win) -> bool {
    s.pins.iter().any(|p| same_app(p, w))
}

/// Key that makes windows share one button: the packaged-app id, else the exe.
pub(crate) fn app_key(w: &Win) -> String {
    match (&w.aumid, w.exe.is_empty()) {
        (Some(a), _) => a.to_lowercase(),
        (None, false) => w.exe.clone(),
        (None, true) => format!("hwnd:{}", w.hwnd.0 as usize),
    }
}

/// Windows that are not under a pin, grouped by app in order of first appearance.
/// Each group is the indices into `s.wins`.
pub(crate) fn groups(s: &State) -> Vec<Vec<usize>> {
    let mut keys: Vec<String> = vec![];
    let mut out: Vec<Vec<usize>> = vec![];
    for (i, w) in s.wins.iter().enumerate() {
        if pinned_exe(s, w) {
            continue;
        }
        let k = app_key(w);
        match keys.iter().position(|x| *x == k) {
            Some(g) => out[g].push(i),
            None => {
                keys.push(k);
                out.push(vec![i]);
            }
        }
    }
    out
}

/// Window groups and the windows under each pin, worked out once per paint or hit test.
pub(crate) struct Groups {
    /// Unpinned windows by app, as `groups` returns them.
    pub grp: Vec<Vec<usize>>,
    /// Windows under each pin, as `pin_wins` returns them.
    pub pins: Vec<Vec<usize>>,
}

impl Groups {
    pub(crate) fn of(s: &State) -> Self {
        Groups { grp: groups(s), pins: (0..s.pins.len()).map(|p| pin_wins(s, p)).collect() }
    }

    /// The windows behind a bar button: a group's, or a pin's running ones.
    pub(crate) fn of_kind(&self, kind: Kind) -> &[usize] {
        let ws = match kind {
            Kind::Win(g) => self.grp.get(g),
            Kind::Pin(p) => self.pins.get(p),
            _ => None,
        };
        ws.map_or(&[], |v| &v[..])
    }
}

/// The windows of the unpinned group that holds `h`, or just `h` when it is in none.
pub(crate) fn group_hwnds(s: &State, h: HWND) -> Vec<HWND> {
    let Some(j) = s.wins.iter().position(|w| w.hwnd == h) else { return vec![] };
    let grp = groups(s).into_iter().find(|g| g.contains(&j));
    grp.map_or_else(|| vec![h], |g| g.iter().map(|&k| s.wins[k].hwnd).collect())
}
