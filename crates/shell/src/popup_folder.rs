//! Where a folder set to show its contents opens: its page in the grid popup, from a bar pin, a
//! More row standing for that pin, or a row of a group popup. A grid tile opens it inside the
//! grid popup (`popup_grid_model`). Start menu tiles always open File Explorer.

use super::*;
use popup_grid_open::{show_folder, Folder};

impl Pin {
    /// Whether a click on this pin opens a popup by itself: a group's rows, or a folder's page.
    pub(crate) fn opens_popup(&self) -> bool {
        self.target.is_none() || self.contents
    }

    /// The folder whose page a click on this pin opens, read at pin generation `generation`.
    fn contents(&self, generation: u64) -> Option<Folder> {
        let path = self.target.as_ref().filter(|_| self.contents)?;
        Some(Folder { label: self.label.clone(), path: path.clone(), generation })
    }
}

/// The folder page bar pin `i` opens, if it is a folder set to show its contents.
pub(crate) fn pin_folder(s: &State, i: usize) -> Option<Folder> {
    s.pins.get(i)?.contents(s.pins_generation)
}

/// The folder page row `row` of group pin `group` opens, if that item is a folder set to show its
/// contents.
pub(crate) fn item_folder(s: &State, group: usize, row: usize) -> Option<Folder> {
    s.pins.get(group)?.items.get(row)?.contents(s.pins_generation)
}

/// Replace the open group popup with the page of `folder`, one of its rows, anchored to that
/// popup's button where it is now and with no Back. Nothing opens if that popup is gone or its
/// button is no longer on the bar (a rescan moved it into More), so its rows stay open.
///
/// # Safety
///
/// `bar` must be the live bar window on the COM/GDI+-initialized UI thread, with no STATE borrow
/// held.
pub(crate) unsafe fn open_item(bar: HWND, group: usize, folder: Folder) {
    let kind = STATE.with(|s| s.borrow().popup_kind);
    // A rescan since the group popup opened may have moved its button: read it fresh, as a More
    // row does, so `popup_window::show` does not take the old rect for a stale swap.
    if let Some(anchor) = item_anchor(kind, |k| input::button_screen_rect(bar, k)) {
        show_folder(bar, Kind::Pin(group), anchor, folder);
    }
}

/// The button a group popup's folder page opens at: the button `kind` of the open popup, at the
/// rect `rect` reads for it now. None when no popup is open or that button is not on the bar.
fn item_anchor(kind: Option<Kind>, rect: impl FnOnce(Kind) -> Option<RECT>) -> Option<(Kind, RECT)> {
    let kind = kind?;
    rect(kind).map(|r| (kind, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(target: Option<&str>, contents: bool) -> Pin {
        Pin {
            label: "Docs".into(),
            target: target.map(Into::into),
            exe: String::new(),
            icon: HICON::default(),
            img: None,
            aumid: None,
            local: None,
            synced: false,
            items: vec![],
            contents,
        }
    }

    #[test]
    fn groups_and_contents_folders_open_popups_and_plain_folders_do_not() {
        assert!(pin(None, false).opens_popup(), "a group");
        assert!(pin(Some(r"C:\Docs"), true).opens_popup(), "a folder showing its contents");
        assert!(!pin(Some(r"C:\Docs"), false).opens_popup(), "a folder opening in Explorer");
    }

    #[test]
    fn only_a_contents_folder_names_a_page_at_its_generation() {
        let Folder { label, path, generation } = pin(Some(r"C:\Docs"), true).contents(7).unwrap();
        assert_eq!((label.as_str(), path.as_str(), generation), ("Docs", r"C:\Docs", 7));
        assert!(pin(Some(r"C:\Docs"), false).contents(7).is_none());
        // A group is never a folder page, even if it were marked.
        assert!(pin(None, true).contents(7).is_none());
    }

    #[test]
    fn a_folder_row_opens_at_its_button_where_it_is_now() {
        let now = RECT { left: 40, top: 0, right: 80, bottom: 48 };
        assert_eq!(item_anchor(Some(Kind::Pin(2)), |_| Some(now)), Some((Kind::Pin(2), now)));
        // The group button moved into More: the rows stay open.
        assert_eq!(item_anchor(Some(Kind::Pin(2)), |_| None), None);
        // The popup is gone: its button is not read.
        assert_eq!(item_anchor(None, |_| unreachable!()), None);
    }

    #[test]
    fn group_rows_name_their_folder_pages() {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let mut group = pin(None, false);
            group.items = vec![pin(Some("app.exe"), false), pin(Some(r"C:\Docs"), true)];
            let saved = (std::mem::replace(&mut s.pins, vec![group, pin(Some(r"C:\Docs"), true)]), s.pins_generation);
            s.pins_generation = 3;
            assert!(item_folder(&s, 0, 0).is_none());
            assert_eq!(item_folder(&s, 0, 1).map(|f| f.generation), Some(3));
            assert!(item_folder(&s, 0, 2).is_none() && item_folder(&s, 5, 0).is_none());
            assert_eq!(pin_folder(&s, 1).map(|f| f.path), Some(r"C:\Docs".into()));
            assert!(pin_folder(&s, 0).is_none());
            (s.pins, s.pins_generation) = saved;
        });
    }
}
