//! Prepare the popup's style, geometry and row icons before replacing the current window.

use super::*;
use std::rc::Rc;

/// A popup's row images, freed with the popup. Every grid row shares one folder bitmap.
pub(crate) type RowImages = Vec<Option<Rc<logo::Img>>>;

pub(super) struct Content {
    pub look: Look,
    pub view: popup_rows::View,
    pub width: i32,
    pub height: i32,
    pub images: RowImages,
    pub generation: u64,
}

/// Read live pin and window resources under a borrow, then ask the shell for missing group
/// icons outside it. The caller checks the pin generation before publishing the rows.
pub(super) unsafe fn prepare(
    pin: usize,
    grids: &popup_more::Grids,
    pins: &[usize],
    wins: &[HWND],
    work_h: i32,
) -> Content {
    let (mut content, missing) = STATE.with(|s| {
        let s = s.borrow();
        let look = Look::new(&s);
        let rows = look.rows;
        let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
        let (len, images, missing) = if grids.is_empty() && pins.is_empty() && wins.is_empty() {
            let missing: Vec<_> = items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.icon.is_invalid())
                .map(|(i, it)| (i, it.aumid.clone(), it.target.clone().unwrap_or_default()))
                .collect();
            let images = if missing.is_empty() { vec![] } else { (0..items.len()).map(|_| None).collect() };
            (items.len(), images, missing)
        } else {
            // Scale the bar's pin and window images, and the one folder icon of the grid rows, to
            // the row icon size once per popup. GDI only: nothing is pumped under the borrow.
            let folder = s.grid_icon.as_ref().filter(|_| !grids.is_empty());
            let folder = folder.and_then(|i| logo::from_hicon(i.handle(), rows.icon)).map(Rc::new);
            let images: Vec<_> = popup_more::rows(grids, pins, wins)
                .map(|row| match popup_more::face(&s, row) {
                    (_, Some(img), _) => logo::rescale(img, rows.icon).map(Rc::new),
                    (icon, None, _) if matches!(row, popup_more::Row::Grid(_)) && !icon.is_invalid() => folder.clone(),
                    _ => None,
                })
                .collect();
            (images.len(), images, vec![])
        };
        let view = popup_rows::View::new(len, rows.avail(work_h, look.st.m.gap), rows.row);
        let width = look.width(&s, pin, popup_more::rows(grids, pins, wins), len);
        let height = rows.height(view.shown);
        (Content { look, view, width, height, images, generation: s.pins_generation }, missing)
    });
    // Group items with no file icon (such as App Execution Alias stubs) use a shell image.
    let px = content.look.rows.icon;
    for (i, aumid, target) in missing {
        content.images[i] = aumid
            .as_deref()
            .and_then(|a| shellimg::from_aumid(a, px))
            .or_else(|| shellimg::from_path(&resolve(&target), px))
            .map(Rc::new);
    }
    content
}

#[cfg(test)]
#[path = "popup_prepare_tests.rs"]
mod tests;
