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

pub(crate) struct GridIcon {
    icon: HICON,
    /// `icon` scaled to the drawn size when it was loaded, so paint creates no image.
    img: Option<logo::Img>,
}

impl GridIcon {
    /// Take ownership of `icon` and scale it to `px`.
    ///
    /// # Safety
    ///
    /// `icon` must be a live `HICON` that nothing else destroys.
    pub(crate) unsafe fn new(icon: HICON, px: i32) -> Self {
        Self { icon, img: logo::from_hicon(icon, px) }
    }

    /// Borrow the icon handle. The wrapper retains ownership.
    pub(crate) fn handle(&self) -> HICON {
        self.icon
    }

    /// Draw the icon centred in `r`; `px` sizes the fallback when scaling failed.
    ///
    /// # Safety
    ///
    /// `hdc` must be a live GDI device context.
    pub(crate) unsafe fn draw(&self, hdc: HDC, r: &RECT, px: i32) {
        match &self.img {
            Some(img) => {
                logo::draw(hdc, img, r.left + (r.right - r.left - img.px) / 2, r.top + (r.bottom - r.top - img.px) / 2)
            }
            // Straight from the owned HICON: `draw_icon` would fill the lazy icon cache here.
            None => {
                let x = r.left + (r.right - r.left - px) / 2;
                let y = r.top + (r.bottom - r.top - px) / 2;
                let _ = DrawIconEx(hdc, x, y, self.icon, px, px, 0, None, DI_NORMAL);
            }
        }
    }
}

impl Drop for GridIcon {
    fn drop(&mut self) {
        // SAFETY: The stock icon is owned by this wrapper and is destroyed once.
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
    // SAFETY: SIID_FOLDER is a valid stock icon ID, and `sync_icon_with` holds no borrow here.
    unsafe { sync_icon_with(rebuild, || stock_icon(SIID_FOLDER)) }
}

/// `sync_icon` with the icon query passed in.
///
/// # Safety
///
/// As `sync_icon`; `query` returns an `HICON` that the caller of `query` owns, or null.
unsafe fn sync_icon_with(rebuild: bool, query: impl FnOnce() -> HICON) {
    let (load, old) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let wanted = !s.adjacent_grids.is_empty();
        if wanted && !rebuild && s.grid_icon.is_some() {
            return (false, None);
        }
        // Icon size and DPI changes rebuild the pins, which replaces this image with them.
        (wanted, s.grid_icon.take())
    });
    if load {
        let icon = query();
        if !icon.is_invalid() {
            // Read after the query: it can dispatch a resize or DPI rebuild, and the newest size wins.
            let px = STATE.with(|s| icon_px(&s.borrow()));
            // SAFETY: The stock icon is a fresh handle owned by the wrapper from here on.
            let icon = unsafe { GridIcon::new(icon, px) };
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

#[cfg(test)]
#[path = "grid_icon_tests.rs"]
mod icon_tests;
