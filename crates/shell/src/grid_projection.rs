//! Config grid identities and the shared icon for the two adjacent bar regions.

use super::*;

#[derive(Default)]
pub(crate) struct GridProjection {
    pub(crate) leading: Vec<usize>,
    pub(crate) trailing: Vec<usize>,
}

impl GridProjection {
    pub(crate) fn new(cfg: &Config) -> Self {
        let mut grids = Self::default();
        for (index, grid) in cfg.grids.iter().enumerate() {
            let region = match grid.placement {
                Placement::NextToStart => &mut grids.leading,
                Placement::NextToTray => &mut grids.trailing,
                Placement::InTaskbar | Placement::StartMenu => continue,
            };
            if grid.slots.iter().any(|slot| !matches!(slot, Slot::Empty)) {
                region.push(index);
            }
        }
        grids
    }

    fn is_empty(&self) -> bool {
        self.leading.is_empty() && self.trailing.is_empty()
    }
}

pub(crate) struct GridIcon(HICON);

impl GridIcon {
    /// Borrow the icon handle for drawing. The wrapper retains ownership.
    pub(crate) fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for GridIcon {
    fn drop(&mut self) {
        // SAFETY: The icon is owned by this wrapper and is destroyed once.
        unsafe {
            let _ = DestroyIcon(self.handle());
        }
    }
}

/// Keep one stock icon while any adjacent grid needs it, replacing it on a pin rebuild.
///
/// # Safety
///
/// Call on the COM-initialized UI thread without a STATE borrow. The shell query can dispatch messages.
pub(crate) unsafe fn sync_icon(rebuild: bool) {
    // SAFETY: SIID_FOLDER is a valid stock icon ID, and sync_icon_with holds no borrow here.
    unsafe { sync_icon_with(rebuild, || stock_icon(SIID_FOLDER)) }
}

/// Sync the shared icon using the supplied query.
///
/// # Safety
///
/// Call without a STATE borrow. The query must return an owned HICON or null.
unsafe fn sync_icon_with(rebuild: bool, query: impl FnOnce() -> HICON) {
    let (load, old) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let wanted = !s.adjacent_grids.is_empty();
        if wanted && !rebuild && s.grid_icon.is_some() {
            return (false, None);
        }
        (wanted, s.grid_icon.take())
    });
    if load {
        let icon = query();
        if !icon.is_invalid() {
            let icon = GridIcon(icon);
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if !s.adjacent_grids.is_empty() && s.grid_icon.is_none() {
                    s.grid_icon = Some(icon);
                }
            });
        }
    }
    if old.is_some() {
        logo::clear_cache();
        drop(old);
    }
}

#[cfg(test)]
#[path = "grid_projection_tests.rs"]
mod tests;
