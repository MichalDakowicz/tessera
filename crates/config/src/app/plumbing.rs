use super::*;

impl App {
    pub(super) fn save(&mut self) {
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
    pub(super) fn reload(&mut self) {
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
        // A rename prompt or a half-typed name may stand for a grid that is no longer there.
        self.grids.drop_pending();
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
    pub(super) fn retry(&mut self) {
        self.reload();
    }

    /// The user chose to discard the unreadable original (already backed up). Only when the
    /// file is still that original; if it changed meanwhile, open it again instead.
    pub(super) fn start_from_defaults(&mut self) {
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
