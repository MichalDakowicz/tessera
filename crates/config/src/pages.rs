//! Appearance, Taskbar and Search pages. Each returns true when a value changed.

use eframe::egui;
use tessera_core::*;

use crate::start_icon;
use crate::widgets::*;

pub fn appearance(ui: &mut egui::Ui, t: &mut Theme, system_dark: bool) -> bool {
    let mut c = false;
    c |= section(ui, "Theme", |ui| {
        let mut c = row(ui, "Theme", |ui| combo(ui, "theme", &mut t.mode, THEMES));
        c |= row(ui, "Accent", |ui| {
            let mut c = combo(ui, "accent", &mut t.accent_source, ACCENTS);
            ui.add_enabled_ui(t.accent_source == AccentSource::Custom, |ui| {
                let v = parse_hex(&t.accent).unwrap_or(0x22D3EE);
                let mut rgb = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    t.accent = hex(u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]));
                    c = true;
                }
            });
            c
        });
        c |= row(ui, "Popover style", |ui| popover_combo(ui, "popover_style", &mut t.popover_style));
        hint(ui, "Start menu and taskbar popups");
        c
    });
    let pal = palette(t, system_dark, None);
    c |= section(ui, "Colours", |ui| {
        let mut c = row(ui, "Bar colour", |ui| colour_override(ui, &mut t.background, pal.bar_bg));
        c |= row(ui, "Text colour", |ui| colour_override(ui, &mut t.foreground, pal.text));
        c
    });
    c |= section(ui, "Material", |ui| {
        let mut c = row(ui, "Backdrop", |ui| combo(ui, "backdrop", &mut t.backdrop, BACKDROPS));
        hint(ui, "Acrylic and Mica use more GPU and memory");
        c |= row(ui, "Opacity", |ui| ui.add(egui::Slider::new(&mut t.opacity, 30..=100).suffix(" %")).changed());
        hint(ui, "With Acrylic or Mica, opacity sets how much of the bar colour covers the blur");
        c |= row(ui, "Corner radius", |ui| ui.add(egui::Slider::new(&mut t.corner_radius, 0..=24)).changed());
        c
    });
    c
}

pub fn taskbar(ui: &mut egui::Ui, t: &mut Taskbar, s: &mut Start) -> bool {
    let mut c = false;
    c |= section(ui, "Position", |ui| {
        let mut c = row(ui, "Position", |ui| combo(ui, "position", &mut t.position, EDGES));
        c |= row(ui, "Button alignment", |ui| combo(ui, "start_button", &mut t.start_button, ANCHORS));
        hint(ui, "Top and bottom bars only");
        c |= row(ui, "Floating bar", |ui| ui.checkbox(&mut t.floating, "Leave a gap around the bar").changed());
        let floating = t.floating;
        c |= row(ui, "Margin", |ui| ui.add_enabled(floating, egui::Slider::new(&mut t.margin, 0..=32)).changed());
        hint(ui, "Only used when the bar is floating");
        c
    });
    c |= section(ui, "Buttons", |ui| {
        let mut c = row(ui, "Button style", |ui| button_combo(ui, "button_style", &mut t.button_style));
        hint(ui, "Classic is tessera's first look and still needs work");
        c |= row(ui, "Icon size", |ui| ui.add(egui::Slider::new(&mut t.icon_size, 16..=64)).changed());
        c |= row(ui, "Button spacing", |ui| ui.add(egui::Slider::new(&mut t.button_spacing, 0..=16)).changed());
        c |= row(ui, "Labels", |ui| combo(ui, "labels", &mut t.labels, LABELS));
        let titles = t.labels == Labels::Titles;
        c |= row(ui, "Label width", |ui| {
            ui.add_enabled(titles, egui::Slider::new(&mut t.label_width, 80..=320)).changed()
        });
        hint(ui, "Only used with icons and titles");
        c |= row(ui, "Windows pins", |ui| {
            ui.checkbox(&mut t.sync_windows_pins, "Show the Windows taskbar pins first").changed()
        });
        hint(ui, "Read only: the Windows taskbar is never changed");
        c
    });
    c |= section(ui, "Show", |ui| {
        let mut c = row(ui, "Start button", |ui| ui.checkbox(&mut t.show_start, "Show").changed());
        hint(ui, "Hiding the Start button also hides the Start menu");
        let show_start = t.show_start;
        c |= row(ui, "Start icon", |ui| {
            ui.add_enabled_ui(show_start, |ui| start_icon::picker(ui, &mut t.start_icon)).inner
        });
        c |= row(ui, "Clock", |ui| ui.checkbox(&mut t.show_clock, "Show").changed());
        let clock = t.show_clock;
        c |= row(ui, "24-hour clock", |ui| {
            ui.add_enabled(clock, egui::Checkbox::new(&mut t.clock.hour24, "Use 24-hour time")).changed()
        });
        c |= row(ui, "Date", |ui| {
            ui.add_enabled(clock, egui::Checkbox::new(&mut t.clock.show_date, "Show date")).changed()
        });
        c
    });
    c |= section(ui, "Start menu", |ui| {
        row(ui, "Account", |ui| ui.checkbox(&mut s.show_account, "Show account picture and name").changed())
    });
    c
}

pub fn search(ui: &mut egui::Ui, s: &mut Search) -> bool {
    let mut c = section(ui, "Search", |ui| {
        let mut c = row(ui, "Search", |ui| ui.checkbox(&mut s.enabled, "Search my folders").changed());
        c |= row(ui, "Sort by", |ui| combo(ui, "sort", &mut s.sort, SORTS));
        c
    });
    ui.add_space(8.0);
    ui.heading("Folders");
    ui.weak("Extra folders to search. Start menu apps are always included.");
    let mut remove = None;
    for (i, p) in s.index_paths.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(p);
            if ui.small_button("Remove").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        s.index_paths.remove(i);
        c = true;
    }
    if ui.button("+ Add folder").clicked() {
        if let Some(p) = rfd::FileDialog::new().pick_folder() {
            s.index_paths.push(p.to_string_lossy().into_owned());
            c = true;
        }
    }
    c
}
