//! tessera-config: on-demand settings and grid editor.
//!
//! Runs only while open, so its RAM cost does not count against the resident
//! shell. Edits `Config` and writes `%APPDATA%\tessera\config.json` after each
//! finished edit (not while dragging); the shell reloads on file change.

mod autostart;
mod general;
mod grids;
mod load;
mod pages;
mod slots;
mod system;
mod widgets;

use std::time::{Duration, Instant};

use eframe::egui;
use tessera_core::Config;

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Appearance,
    Taskbar,
    Grids,
    Search,
    General,
}

const PAGES: [(Page, &str); 5] = [
    (Page::Appearance, "Appearance"),
    (Page::Taskbar, "Taskbar"),
    (Page::Grids, "Grids"),
    (Page::Search, "Search"),
    (Page::General, "General"),
];

struct App {
    cfg: Config,
    page: Page,
    grids: grids::GridsState,
    general: general::General,
    dirty: bool,
    /// When `cfg` last changed; a save waits for [`QUIET`] after this.
    last_change: Instant,
    /// Warning about the file on disk, shown above the settings.
    warning: Option<String>,
    /// Every save goes through this; while blocked nothing is written.
    save: load::SaveState,
    system_dark: bool,
}

/// Quiet period after the last edit before the file is written.
const QUIET: Duration = Duration::from_millis(250);

/// Whether a pending edit should be written now: nothing is being held down and the quiet period passed.
fn should_save(dirty: bool, pointer_down: bool, since_change: Duration) -> bool {
    dirty && !pointer_down && since_change >= QUIET
}

fn config_path() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("tessera").join("config.json")
}

impl App {
    fn new() -> Self {
        Self::from_opened(load::open(&config_path()))
    }

    fn from_opened(l: load::Opened) -> Self {
        Self {
            cfg: l.cfg,
            page: Page::Appearance,
            grids: Default::default(),
            general: general::General::new(),
            dirty: l.dirty,
            // Already quiet, so a cleanup save goes out on the first frame.
            last_change: Instant::now().checked_sub(QUIET).unwrap_or_else(Instant::now),
            warning: l.warning,
            save: l.save,
            system_dark: system::system_dark(),
        }
    }

    fn save(&mut self) {
        if load::save_to(&config_path(), &self.cfg, self.save) {
            self.dirty = false;
        }
    }

    /// Read the file again (after "Try again"); edits made while blocked are dropped.
    fn retry(&mut self) {
        let page = self.page;
        *self = Self::from_opened(load::open(&config_path()));
        self.page = page;
    }

    /// The user chose to discard the unreadable original (already backed up).
    fn start_from_defaults(&mut self) {
        self.save = load::SaveState::Allowed;
        self.dirty = true;
        self.last_change = Instant::now();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::SidePanel::left("nav").exact_width(150.0).show(ctx, |ui| {
            ui.heading("tessera");
            ui.separator();
            for (p, name) in PAGES {
                ui.selectable_value(&mut self.page, p, name);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.weak("changes save automatically");
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(w) = &self.warning {
                ui.colored_label(ui.visuals().warn_fg_color, w);
                let (mut retry, mut defaults) = (false, false);
                if let load::SaveState::Blocked(how) = self.save {
                    ui.horizontal(|ui| {
                        retry = ui.button("Try again").clicked();
                        if how == load::Unblock::StartFromDefaults {
                            defaults = ui.button("Start from defaults").clicked();
                        }
                    });
                }
                ui.separator();
                if retry {
                    self.retry();
                } else if defaults {
                    self.start_from_defaults();
                }
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let c = &mut self.cfg;
                let changed = match self.page {
                    Page::Grids => grids::grids(ui, &mut self.grids, &mut c.grids),
                    Page::Appearance => pages::appearance(ui, &mut c.theme, self.system_dark),
                    Page::Taskbar => pages::taskbar(ui, &mut c.taskbar),
                    Page::Search => pages::search(ui, &mut c.search),
                    Page::General => self.general.ui(ui, c),
                };
                if changed {
                    self.dirty = true;
                    self.last_change = Instant::now();
                }
            });
        });
        if self.dirty && self.save == load::SaveState::Allowed {
            let since = self.last_change.elapsed();
            let down = ctx.input(|i| i.pointer.any_down());
            if should_save(true, down, since) {
                self.save();
            } else if !down {
                ctx.request_repaint_after(QUIET.saturating_sub(since));
            }
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.dirty {
            self.save();
        }
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([820.0, 600.0]).with_title("tessera settings"),
        ..Default::default()
    };
    eframe::run_native("tessera settings", opts, Box::new(|_| Ok(Box::new(App::new()))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_only_after_release_and_quiet() {
        let q = QUIET;
        assert!(!should_save(false, false, q));
        assert!(!should_save(true, true, q * 4));
        assert!(!should_save(true, false, q / 2));
        assert!(should_save(true, false, q));
    }
}
