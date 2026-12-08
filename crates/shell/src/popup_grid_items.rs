//! The tiles of the open grid popup's page: label, icon source and whether each acts, built
//! from the page's slots.

use super::*;
use popup_grid_model::{Model, PageKind};

/// Where a tile's icon comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// A packaged app, by AppUserModelID.
    Aumid(String),
    App(String),
    Folder(String),
    /// A group draws the stock folder icon; there is nothing to look up.
    Group,
    /// An entry of a folder page draws the stock folder or document icon, from its directory
    /// record alone: no thumbnail, shortcut target or file is read for it.
    Entry {
        folder: bool,
    },
}

/// One filled tile, in the page's slot order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub label: String,
    pub source: Source,
    pub enabled: bool,
}

/// Longest label kept, in chars: two tile lines show far fewer, and `paint::text` draws this
/// many without allocating.
pub(crate) const LABEL_MAX: usize = 120;

/// The tile for `slot`, or None for a hole. Labels follow the bar pins: the saved label, else
/// the file stem, or the application part of an AppUserModelID.
pub(crate) fn item(slot: &Slot, enabled: bool) -> Option<Item> {
    let named = |label: &Option<String>| label.clone().filter(|l| !l.is_empty());
    let stem =
        |path: &str| Path::new(path).file_stem().map_or_else(|| path.into(), |s| s.to_string_lossy().into_owned());
    let (label, source) = match slot {
        Slot::Empty => return None,
        Slot::App { path, label } => match path.strip_prefix(winpins::APPS_FOLDER) {
            Some(aumid) => {
                let app = aumid.rsplit('!').next().unwrap_or(aumid);
                (named(label).unwrap_or_else(|| app.into()), Source::Aumid(aumid.into()))
            }
            None => (named(label).unwrap_or_else(|| stem(path)), Source::App(path.clone())),
        },
        Slot::Folder { path, label, .. } => (named(label).unwrap_or_else(|| stem(path)), Source::Folder(path.clone())),
        Slot::Group { label, .. } => (label.clone(), Source::Group),
    };
    Some(Item { label: label.chars().take(LABEL_MAX).collect(), source, enabled })
}

/// The page's tiles up to its last filled slot; None is a hole. A group or folder page with none
/// keeps one hole, so its message has a cell to show in.
pub(crate) fn page_items(model: &Model) -> Vec<Option<Item>> {
    let Some(page) = model.page() else { return vec![] };
    let slots = &page.slots[..page.extent()];
    let folder = matches!(page.kind, PageKind::Folder { .. });
    let mut items: Vec<_> = slots.iter().enumerate().map(|(i, s)| item(s, page.actionable(i))).collect();
    if folder {
        for item in items.iter_mut().flatten() {
            item.source = Source::Entry { folder: matches!(item.source, Source::Folder(_)) };
        }
    }
    if items.is_empty() && (folder || page.kind == PageKind::Group) {
        items.push(None);
    }
    items
}
