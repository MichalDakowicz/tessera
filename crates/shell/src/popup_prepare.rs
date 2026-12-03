//! Prepare the popup's style, geometry and row icons before replacing the current window.

use super::*;

pub(super) struct Content {
    pub look: Look,
    pub view: popup_rows::View,
    pub width: i32,
    pub height: i32,
    pub images: Vec<Option<logo::Img>>,
    pub generation: u64,
}

/// Read live pin and window resources under a borrow, then ask the shell for missing group
/// icons outside it. The caller checks the pin generation before publishing the rows.
pub(super) unsafe fn prepare(pin: usize, pins: &[usize], wins: &[HWND], work_h: i32) -> Content {
    let (mut content, missing) = STATE.with(|s| {
        let s = s.borrow();
        let look = Look::new(&s);
        let rows = look.rows;
        let items = s.pins.get(pin).map_or(&[][..], |p| &p.items[..]);
        let (len, images, missing) = if pins.is_empty() && wins.is_empty() {
            let missing: Vec<_> = items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.icon.is_invalid())
                .map(|(i, it)| (i, it.aumid.clone(), it.target.clone().unwrap_or_default()))
                .collect();
            let images = if missing.is_empty() { vec![] } else { (0..items.len()).map(|_| None).collect() };
            (items.len(), images, missing)
        } else {
            // Scale the bar's pin and window images to the row icon size once per popup.
            let pin_imgs = pins.iter().map(|&i| s.pins.get(i).and_then(|p| p.img.as_ref()));
            let win_imgs = wins.iter().map(|h| s.wins.iter().find(|w| w.hwnd == *h).and_then(|w| w.img.as_ref()));
            let images = pin_imgs.chain(win_imgs).map(|i| i.and_then(|i| logo::rescale(i, rows.icon))).collect();
            (pins.len() + wins.len(), images, vec![])
        };
        let view = popup_rows::View::new(len, rows.avail(work_h, look.st.m.gap), rows.row);
        let width = look.width(&s, pin, pins, wins, len);
        let height = rows.height(view.shown);
        (Content { look, view, width, height, images, generation: s.pins_generation }, missing)
    });
    // Group items with no file icon (such as App Execution Alias stubs) use a shell image.
    let px = content.look.rows.icon;
    for (i, aumid, target) in missing {
        content.images[i] = aumid
            .as_deref()
            .and_then(|a| shellimg::from_aumid(a, px))
            .or_else(|| shellimg::from_path(&resolve(&target), px));
    }
    content
}
