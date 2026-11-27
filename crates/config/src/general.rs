//! General page: start with Windows, and reset to defaults.

use std::path::PathBuf;

use eframe::egui;
use tessera_core::Config;

use crate::autostart;
use crate::widgets::*;

pub struct General {
    shell: Option<PathBuf>,
    state: autostart::Startup,
    error: Option<String>,
    confirm_reset: bool,
}

impl General {
    /// Reads the Run value once; it is re-read after each write.
    pub fn new() -> Self {
        let shell = autostart::shell_exe();
        let state = autostart::status(shell.as_deref());
        Self { shell, state, error: None, confirm_reset: false }
    }

    /// Draw the page. Returns true when `cfg` was reset and must be saved.
    pub fn ui(&mut self, ui: &mut egui::Ui, cfg: &mut Config) -> bool {
        let mut reset = false;
        section(ui, "Startup", |ui| {
            let found = self.shell.is_some();
            row(ui, "Windows startup", |ui| {
                let mut on = self.state == autostart::Startup::On;
                if ui.add_enabled(found, egui::Checkbox::new(&mut on, "Start tessera with Windows")).changed() {
                    if let Some(exe) = &self.shell {
                        self.error = autostart::set_enabled(on, exe).err();
                    }
                    self.state = autostart::status(self.shell.as_deref());
                }
                false
            });
            if !found {
                hint(ui, "tessera.exe was not found next to this app");
            } else if self.state == autostart::Startup::Elsewhere {
                hint(ui, "Startup points to another copy of tessera; tick to use this one");
            }
            if let Some(e) = &self.error {
                ui.label("");
                ui.label(
                    egui::RichText::new(format!("Could not change startup: {e}")).weak().color(egui::Color32::RED),
                );
                ui.end_row();
            }
            false
        });
        section(ui, "Reset", |ui| {
            row(ui, "Defaults", |ui| {
                if ui.button("Reset appearance and taskbar…").clicked() {
                    self.confirm_reset = true;
                }
                false
            });
            hint(ui, "Grids and search folders are kept");
            false
        });
        if self.confirm_reset {
            let mut close = false;
            egui::Window::new("Reset settings")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label(
                        "Reset appearance and taskbar settings to their defaults? Grids and search folders are kept.",
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Reset").clicked() {
                            cfg.theme = Default::default();
                            cfg.taskbar = Default::default();
                            reset = true;
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if close {
                self.confirm_reset = false;
            }
        }
        reset
    }
}
