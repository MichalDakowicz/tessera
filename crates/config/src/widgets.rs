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
    (SearchSort::Recent, "Recently used"),
    (SearchSort::Name, "Name"),
    (SearchSort::Size, "Size"),
    (SearchSort::Modified, "Date modified"),
];
/// Placements the shell can draw today.
pub const PLACEMENTS: &[(Placement, &str)] =
    &[(Placement::InTaskbar, "In the taskbar"), (Placement::StartMenu, "In the Start menu")];

fn name_of<T: PartialEq + Copy>(value: T, table: &[(T, &'static str)]) -> &'static str {
    table.iter().find(|(v, _)| *v == value).map_or("", |(_, n)| n)
}

/// Combo box showing plain labels from `table`. Returns true when changed.
pub fn combo<T: PartialEq + Copy>(ui: &mut egui::Ui, id: &str, value: &mut T, table: &[(T, &'static str)]) -> bool {
    combo_with(ui, id, value, table, name_of(*value, table))
}

/// Like [`combo`] but with explicit text for the closed state.
pub fn combo_with<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    table: &[(T, &'static str)],
    shown: &str,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        for (v, name) in table {
            changed |= ui.selectable_value(value, *v, *name).changed();
        }
    });
    changed
}

/// Placement combo; an unsupported loaded value is shown read-only as the closed text.
pub fn placement_combo(ui: &mut egui::Ui, id: &str, value: &mut Placement) -> bool {
    let shown = match value {
        Placement::NextToStart => "Next to Start (not shown yet)",
        Placement::NextToTray => "Next to tray (not shown yet)",
        _ => name_of(*value, PLACEMENTS),
    };
    combo_with(ui, id, value, PLACEMENTS, shown)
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
        assert_eq!(name_of(Labels::Titles, LABELS), "Icons and titles");
        assert_eq!(name_of(Anchor::Center, ANCHORS), "Centre");
        assert_eq!(name_of(SearchSort::Recent, SORTS), "Recently used");
    }

    #[test]
    fn hex_formats() {
        assert_eq!(hex(0x0A0B0C), "#0A0B0C");
    }
}
