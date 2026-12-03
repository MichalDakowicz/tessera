//! AppsFolder enumeration and shortcut deduplication on the Start scan thread.

use std::collections::HashSet;

use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellLinkW, SHGetKnownFolderItem, ShellLink,
    KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

use shortcut_names::ShortcutNames;

use super::start_search::Entry;
use super::wide;

#[path = "start_shortcut_names.rs"]
mod shortcut_names;

#[cfg(test)]
#[path = "start_scan_profile.rs"]
pub(super) mod profile;

pub(super) fn alias_matches(entry: &Entry, query: &str) -> bool {
    let Some((family, _)) = entry.aumid().and_then(|id| id.split_once('!')) else { return false };
    let Some((package, _)) = family.rsplit_once('_') else { return false };
    let alias = package.rsplit('.').next().unwrap_or(package);
    // Generic Windows prefix is not a useful app name.
    alias.char_indices().filter(|(i, c)| *i == 0 || c.is_uppercase()).any(|(i, _)| {
        let part = &alias[i..];
        !part.to_ascii_lowercase().starts_with("windows")
            && part.get(..query.len()).is_some_and(|p| p.eq_ignore_ascii_case(query))
    })
}

pub(super) fn scan(shortcuts: Vec<(String, String)>, cancelled: impl Fn() -> bool) -> Vec<Entry> {
    if cancelled() {
        return vec![];
    }
    // SAFETY: this is the scan thread. All COM objects stay here and are released before uninit.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
            return vec![];
        }
        let apps = enumerate_apps(&cancelled).unwrap_or_default();
        let found = if apps.is_empty() || cancelled() {
            vec![]
        } else {
            // The shortcut walk emits siblings together. Keep their Shell folder bound for this group.
            let mut names = ShortcutNames::default();
            let identities = shortcuts.into_iter().take_while(|_| !cancelled()).map(|(name, path)| {
                let is_link = path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("lnk"));
                let id = if is_link { shortcut_aumid(&path) } else { None };
                let localized = if is_link && id.is_none() && !cancelled() { names.get(&path) } else { None };
                (name, id, localized)
            });
            merge_apps(identities, apps, &cancelled)
        };
        CoUninitialize();
        found
    }
}

unsafe fn shortcut_aumid(path: &str) -> Option<String> {
    #[cfg(test)]
    let _timing = profile::measure(profile::Phase::ShortcutProperties);
    const KEY: PROPERTYKEY =
        PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

    // SAFETY: called in the scan apartment, with a live, terminated path for Load.
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let file: IPersistFile = link.cast().ok()?;
    let path = wide(path);
    file.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
    let store: IPropertyStore = link.cast().ok()?;
    let mut value = store.GetValue(&KEY).ok()?;
    let id = PropVariantToStringAlloc(&value).ok().and_then(|ptr| {
        let id = ptr.to_string().ok();
        CoTaskMemFree(Some(ptr.0.cast()));
        id
    });
    let _ = PropVariantClear(&mut value);
    id.filter(|id| !id.is_empty())
}

unsafe fn item_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: GetDisplayName transfers a COM-allocated, terminated string.
    shell_string(item.GetDisplayName(kind).ok()?)
}

unsafe fn shell_string(ptr: PWSTR) -> Option<String> {
    // SAFETY: callers transfer a COM-allocated, terminated string.
    if ptr.is_null() {
        return None;
    }
    let name = ptr.to_string().ok();
    CoTaskMemFree(Some(ptr.0.cast()));
    name.filter(|name| !name.is_empty())
}

unsafe fn enumerate_apps(cancelled: &impl Fn() -> bool) -> windows::core::Result<Vec<Entry>> {
    #[cfg(test)]
    let _timing = profile::measure(profile::Phase::AppsFolder);
    let mut apps = Vec::new();
    if cancelled() {
        return Ok(apps);
    }
    // SAFETY: the calling thread has COM initialized. Next writes at most one item into slot.
    let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
    if cancelled() {
        return Ok(apps);
    }
    let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
    while !cancelled() {
        let mut slot = [None];
        if items.Next(&mut slot, None).is_err() || cancelled() {
            break;
        }
        // Next returns S_FALSE as Ok at end of enumeration.
        let Some(item) = slot[0].take() else { break };
        if let (Some(name), Some(id)) =
            (item_name(&item, SIGDN_NORMALDISPLAY), item_name(&item, SIGDN_PARENTRELATIVEPARSING))
        {
            apps.push(Entry::shell_app(name, &id));
        }
    }
    Ok(apps)
}

/// Keep shortcut entries in the first batch. A shortcut with an explicit ID matches only by ID.
fn merge_apps(
    shortcuts: impl IntoIterator<Item = (String, Option<String>, Option<String>)>,
    mut apps: Vec<Entry>,
    cancelled: impl Fn() -> bool,
) -> Vec<Entry> {
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for (name, id, localized) in shortcuts {
        if let Some(id) = id {
            ids.insert(id.to_lowercase());
        } else {
            names.insert(name.to_lowercase());
            if let Some(name) = localized {
                names.insert(name.to_lowercase());
            }
        }
    }
    apps.retain(|app| {
        !cancelled() && !names.contains(&app.lname) && app.aumid().is_some_and(|id| ids.insert(id.to_lowercase()))
    });
    if cancelled() {
        vec![]
    } else {
        apps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_ids_take_precedence_over_names() {
        let shortcuts = [("Editor".into(), Some("Vendor.Editor".into()), Some("Localized Editor".into()))];
        let found = merge_apps(
            shortcuts,
            vec![
                Entry::shell_app("Different name".into(), "vendor.editor"),
                Entry::shell_app("Localized Editor".into(), "Other.Editor"),
            ],
            || false,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].aumid(), Some("Other.Editor"));
    }

    #[test]
    fn dedupes_names_without_shortcut_ids_and_repeated_app_ids() {
        let shortcuts = [("Editor".into(), None, Some("Éditeur".into()))];
        let found = merge_apps(
            shortcuts,
            vec![
                Entry::shell_app("éditeur".into(), "Vendor.Editor"),
                Entry::shell_app("Calculator".into(), "Store.Calculator"),
                Entry::shell_app("Calculator again".into(), "store.calculator"),
            ],
            || false,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Calculator");
    }
}
