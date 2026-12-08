//! Shared UI helpers: label-table combos, headed sections, two-column rows.

use eframe::egui;
use tessera_core::*;

pub const THEMES: &[(ThemeMode, &str)] =
    &[(ThemeMode::System, "System"), (ThemeMode::Light, "Light"), (ThemeMode::Dark, "Dark")];
pub const BACKDROPS: &[(Backdrop, &str)] =
    &[(Backdrop::Solid, "Solid"), (Backdrop::Acrylic, "Acrylic"), (Backdrop::Mica, "Mica")];
pub const ACCENTS: &[(AccentSource, &str)] =
    &[(AccentSource::Custom, "Custom colour"), (AccentSource::System, "Windows accent")];
pub const EDGES: &[(Edge, &str)] =
    &[(Edge::Bottom, "Bottom"), (Edge::Top, "Top"), (Edge::Left, "Left"), (Edge::Right, "Right")];
pub const ANCHORS: &[(Anchor, &str)] = &[(Anchor::Left, "Left"), (Anchor::Center, "Centre")];
pub const LABELS: &[(Labels, &str)] = &[(Labels::Icons, "Icons only"), (Labels::Titles, "Icons and titles")];
pub const SORTS: &[(SearchSort, &str)] = &[
    (SearchSort::Relevance, "Relevance"),
    (SearchSort::Name, "Name"),
    (SearchSort::Size, "Size"),
    (SearchSort::Modified, "Date modified"),
];
/// Grid placements, in dropdown order.
pub const PLACEMENTS: &[(Placement, &str)] = &[
    (Placement::InTaskbar, "In the taskbar"),
    (Placement::NextToStart, "Next to Start"),
    (Placement::NextToTray, "Next to the tray"),
    (Placement::StartMenu, "In the Start menu"),
];

/// Popover styles the shell can draw today, in dropdown order.
pub const POPOVER_STYLES: &[(PopoverStyle, &str)] = &[
    (PopoverStyle::Windows, "Windows 11"),
    (PopoverStyle::Compact, "Compact"),
    (PopoverStyle::Square, "Square"),
    (PopoverStyle::Soft, "Soft"),
];

/// Bar button looks the shell can draw, in dropdown order.
pub const BUTTON_STYLES: &[(ButtonStyle, &str)] =
    &[(ButtonStyle::Windows, "Windows 11"), (ButtonStyle::Classic, "Classic (needs work)")];

fn name_of<T: PartialEq>(value: &T, table: &[(T, &'static str)]) -> &'static str {
    table.iter().find(|(v, _)| v == value).map_or("", |(_, n)| n)
}

/// Combo box showing plain labels from `table`. Returns true when changed.
pub fn combo<T: PartialEq + Clone>(ui: &mut egui::Ui, id: &str, value: &mut T, table: &[(T, &'static str)]) -> bool {
    let shown = name_of(value, table);
    combo_with(ui, id, value, table, shown)
}

/// Like [`combo`] but with explicit text for the closed state.
pub fn combo_with<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    table: &[(T, &'static str)],
    shown: &str,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        for (v, name) in table {
            changed |= ui.selectable_value(value, v.clone(), *name).changed();
        }
    });
    changed
}

/// Closed text of the popover style combo: a value not in the list is named, not hidden.
fn popover_shown(value: &PopoverStyle) -> String {
    match name_of(value, POPOVER_STYLES) {
        "" => format!("Unknown ({})", value.name()),
        name => name.to_string(),
    }
}

/// Popover style combo; an unlisted value is kept until another item is picked.
pub fn popover_combo(ui: &mut egui::Ui, id: &str, value: &mut PopoverStyle) -> bool {
    let shown = popover_shown(value);
    combo_with(ui, id, value, POPOVER_STYLES, &shown)
}

/// Closed text of the button style combo: a value not in the list is named, not hidden.
fn button_shown(value: &ButtonStyle) -> String {
    match name_of(value, BUTTON_STYLES) {
        "" => format!("Unknown ({})", value.name()),
        name => name.to_string(),
    }
}

/// Button style combo; an unlisted value is kept until another item is picked.
pub fn button_combo(ui: &mut egui::Ui, id: &str, value: &mut ButtonStyle) -> bool {
    let shown = button_shown(value);
    combo_with(ui, id, value, BUTTON_STYLES, &shown)
}

/// A headed section whose body is a two-column grid. Returns true when changed.
pub fn section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    ui.add_space(8.0);
    ui.heading(title);
    ui.add_space(4.0);
    egui::Grid::new(title).num_columns(2).spacing([24.0, 8.0]).show(ui, body).inner
}

/// One row: label on the left, control on the right. The control reports a change.
pub fn row(ui: &mut egui::Ui, label: &str, control: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    ui.label(label);
    let changed = control(ui);
    ui.end_row();
    changed
}

/// A weak hint line under the control column.
pub fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label("");
    ui.weak(text);
    ui.end_row();
}

/// Colour override: "Use theme colour" checkbox, else a picker. `theme_default` seeds the picker.
pub fn colour_override(ui: &mut egui::Ui, value: &mut Option<String>, theme_default: u32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let mut auto = value.is_none();
        if ui.checkbox(&mut auto, "Use theme colour").changed() {
            *value = if auto { None } else { Some(hex(theme_default)) };
            changed = true;
        }
        if let Some(h) = value {
            let c = parse_hex(h).unwrap_or(theme_default);
            let mut rgb = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                *h = hex(u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]));
                changed = true;
            }
        }
    });
    changed
}

pub fn hex(c: u32) -> String {
    format!("#{:06X}", c & 0xFF_FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_plain() {
        assert_eq!(name_of(&Labels::Titles, LABELS), "Icons and titles");
        assert_eq!(name_of(&Anchor::Center, ANCHORS), "Centre");
        assert_eq!(name_of(&SearchSort::Modified, SORTS), "Date modified");
    }

    #[test]
    fn every_placement_is_listed_and_round_trips() {
        let names: Vec<_> = PLACEMENTS.iter().map(|(_, n)| *n).collect();
        assert_eq!(names, ["In the taskbar", "Next to Start", "Next to the tray", "In the Start menu"]);
        for (p, _) in PLACEMENTS {
            let mut cfg = Config::default();
            cfg.grids.push(Grid { name: "g".into(), placement: *p, columns: 2, rows: 1, slots: vec![] });
            let (back, clean) = Config::load_checked(&cfg.to_json().unwrap());
            assert!(clean);
            assert_eq!(back.grids.last().unwrap().placement, *p);
        }
        let (cfg, clean) = Config::load_checked(
            r#"{"grids":[{"name":"a","placement":"next_to_tray","columns":2,"rows":1,"slots":[]}]}"#,
        );
        assert!(clean);
        assert_eq!(cfg.grids[0].placement, Placement::NextToTray);
    }

    #[test]
    fn popover_styles_list_in_order_and_unknown_values_survive() {
        let names: Vec<_> = POPOVER_STYLES.iter().map(|(_, n)| *n).collect();
        assert_eq!(names, ["Windows 11", "Compact", "Square", "Soft"]);
        assert_eq!(popover_shown(&Theme::default().popover_style), "Windows 11");
        assert_eq!(popover_shown(&PopoverStyle::Compact), "Compact");
        assert_eq!(popover_shown(&PopoverStyle::Square), "Square");
        assert_eq!(popover_shown(&PopoverStyle::Soft), "Soft");
        assert_eq!(popover_shown(&PopoverStyle::Other("Soft".into())), "Unknown (Soft)");

        let (mut cfg, clean) = Config::load_checked(r#"{"theme":{"popover_style":"glass"}}"#);
        assert!(clean);
        assert_eq!(popover_shown(&cfg.theme.popover_style), "Unknown (glass)");
        // Another setting changes and the file is saved: the value is written back as it was.
        cfg.theme.opacity = 80;
        let (back, clean) = Config::load_checked(&cfg.to_json().unwrap());
        assert!(clean);
        assert_eq!(back.theme.popover_style, PopoverStyle::Other("glass".into()));
        // The listed values are written under their config names.
        let written: Vec<_> = POPOVER_STYLES.iter().map(|(v, _)| v.name()).collect();
        assert_eq!(written, ["windows", "compact", "square", "soft"]);
    }

    #[test]
    fn button_styles_list_windows_first_and_unknown_values_survive() {
        let names: Vec<_> = BUTTON_STYLES.iter().map(|(_, n)| *n).collect();
        assert_eq!(names, ["Windows 11", "Classic (needs work)"]);
        assert_eq!(button_shown(&Taskbar::default().button_style), "Windows 11");
        let (mut cfg, clean) = Config::load_checked(r#"{"taskbar":{"button_style":"glass"}}"#);
        assert!(clean);
        assert_eq!(button_shown(&cfg.taskbar.button_style), "Unknown (glass)");
        cfg.taskbar.icon_size = 32;
        let (back, _) = Config::load_checked(&cfg.to_json().unwrap());
        assert_eq!(back.taskbar.button_style, ButtonStyle::Other("glass".into()));
        let written: Vec<_> = BUTTON_STYLES.iter().map(|(v, _)| v.name()).collect();
        assert_eq!(written, ["windows", "classic"]);
    }

    #[test]
    fn hex_formats() {
        assert_eq!(hex(0x0A0B0C), "#0A0B0C");
    }
}
