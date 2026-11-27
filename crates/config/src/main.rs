//! tessera-config: on-demand settings and grid editor.
//!
//! Runs only while open, so its RAM cost does not count against the resident
//! shell. Edits `Config` and writes `%APPDATA%\tessera\config.json` after each
//! finished edit (not while dragging); the shell reloads on file change.

mod autostart;
mod fresh;
mod general;
mod grids;
mod load;
mod merge;
mod pages;
mod save;
mod slots;
mod system;
mod watch;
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
    /// config.json as last read or written (None: missing); a save checks the file still is this.
    disk: Option<Vec<u8>>,
    /// Why the last save failed; cleared by the next one that works.
    save_error: Option<String>,
    /// Weak note naming what a save kept from edits made outside settings.
    merge_note: Option<String>,
    /// Fingerprint of config.json when it was last read, to notice outside changes cheaply.
    seen: fresh::Stamp,
    /// Wakes the UI on folder changes; stopped on exit.
    watcher: Option<watch::Watcher>,
}

/// Quiet period after the last edit before the file is written.
const QUIET: Duration = Duration::from_millis(250);

/// Whether a pending edit should be written now: nothing is being held down and the quiet period passed.
fn should_save(dirty: bool, pointer_down: bool, since_change: Duration) -> bool {
    dirty && !pointer_down && since_change >= QUIET
}

fn reload_warning(previous: Option<String>, incoming: Option<String>, was_blocked: bool) -> Option<String> {
    incoming.or(if was_blocked { None } else { previous })
}

fn config_path() -> std::path::PathBuf {
    dirs::config_dir().unwrap_or_default().join("tessera").join("config.json")
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let path = config_path();
        fresh::clean_stale_tmp(&path, Duration::from_secs(60));
        let seen = fresh::stamp(&path);
        let mut app = Self::from_opened(load::open(&path), seen);
        app.watcher = path.parent().and_then(|d| watch::Watcher::start(d, ctx.clone()));
        app
    }

    fn from_opened(l: load::Opened, seen: fresh::Stamp) -> Self {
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
            disk: l.disk,
            save_error: None,
            merge_note: None,
            seen,
            watcher: None,
        }
    }

    fn save(&mut self) {
        let path = config_path();
        // Taken before the write: our own write then looks like a change and is re-checked once.
        self.seen = fresh::stamp(&path);
        match save::save_to(&path, &mut self.cfg, self.save, self.disk.as_deref()) {
            save::Saved::Done { disk, outcome } => {
                let (warning, note) = outcome.messages();
                self.warning = warning;
                self.merge_note = note;
                self.disk = Some(disk);
                self.dirty = false;
                self.save_error = None;
            }
            save::Saved::Off => {}
            save::Saved::Blocked { warning, save, disk } => {
                self.warning = Some(warning);
                self.save = save;
                self.disk = disk;
                self.save_error = None;
            }
            save::Saved::Failed(e) => {
                self.save_error = Some(e);
                // Try again after the quiet period, not on every frame.
                self.last_change = Instant::now();
            }
        }
    }

    /// Show the file as it is now: the pages keep their place, edits made while saving was
    /// off or since the last save are dropped.
    fn reload(&mut self) {
        let path = config_path();
        let seen = fresh::stamp(&path);
        let l = load::open(&path);
        let selected = grids::selection_after_reload(&self.cfg.grids, self.grids.selected_grid, &l.cfg.grids);
        if selected.and_then(|i| l.cfg.grids.get(i)).map(|g| &g.name)
            != self.cfg.grids.get(self.grids.selected_grid).map(|g| &g.name)
        {
            self.grids.selected_slot = None;
        }
        self.grids.selected_grid = selected.unwrap_or(0);
        self.cfg = l.cfg;
        self.warning = reload_warning(self.warning.take(), l.warning, self.save != load::SaveState::Allowed);
        self.save = l.save;
        self.dirty = l.dirty;
        self.last_change = Instant::now().checked_sub(QUIET).unwrap_or_else(Instant::now);
        self.disk = l.disk;
        self.save_error = None;
        self.merge_note = None;
        self.seen = seen;
    }

    /// Read the file again (after "Try again").
    fn retry(&mut self) {
        self.reload();
    }

    /// The user chose to discard the unreadable original (already backed up). Only when the
    /// file is still that original; if it changed meanwhile, open it again instead.
    fn start_from_defaults(&mut self) {
        if !save::unchanged_on_disk(&config_path(), self.disk.as_deref()) {
            self.retry();
            return;
        }
        self.cfg = Config::default();
        self.warning = None;
        self.save = load::SaveState::Allowed;
        self.dirty = true;
        self.last_change = Instant::now();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // Nothing unsaved: show what was changed in the file outside settings.
        if !self.dirty && fresh::changed_outside(&config_path(), &mut self.seen, self.disk.as_deref()) {
            self.reload();
        }
        egui::SidePanel::left("nav").exact_width(150.0).show(ctx, |ui| {
            ui.heading("tessera");
            ui.separator();
            for (p, name) in PAGES {
                ui.selectable_value(&mut self.page, p, name);
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                if self.save_error.is_some() {
                    ui.label(egui::RichText::new("could not save changes").weak().color(egui::Color32::RED));
                } else if self.save != load::SaveState::Allowed {
                    ui.weak("saving is off");
                } else {
                    ui.weak("changes save automatically");
                }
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
            if let Some(e) = &self.save_error {
                let text = format!("Could not save config.json: {e}");
                ui.label(egui::RichText::new(text).weak().color(egui::Color32::RED));
            }
            if let Some(n) = &self.merge_note {
                ui.weak(n);
            }
            // While saving is off an edit could never be written, so none can be made.
            let editable = self.save == load::SaveState::Allowed;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_enabled_ui(editable, |ui| {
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
        self.watcher = None;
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
    eframe::run_native("tessera settings", opts, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warning_survives_reload_and_clears_on_save_or_dismiss() {
        let warning = Some("conflict".to_owned());
        assert_eq!(reload_warning(warning.clone(), None, false), warning);
        assert_eq!(reload_warning(None, None, false), None);
        assert_eq!(reload_warning(warning, None, true), None);
        assert_eq!(save::Outcome::default().messages().0, None);
    }

    #[test]
    fn saves_only_after_release_and_quiet() {
        let q = QUIET;
        assert!(!should_save(false, false, q));
        assert!(!should_save(true, true, q * 4));
        assert!(!should_save(true, false, q / 2));
        assert!(should_save(true, false, q));
    }
}
