//! Which status glyphs the installed icon font can draw, and what a cell draws instead when
//! a glyph is missing. Pure; `status_font` measures the coverage.

use crate::status_glyph::{cp, GLYPHS};
use crate::status_layout::StatusItem;

/// Which of `GLYPHS` a font can draw, one bit each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Cover(u64);

impl Cover {
    pub(crate) const ALL: Self = Self((1 << GLYPHS.len()) - 1);

    /// From `GetGlyphIndicesW` output for `GLYPHS` with `GGI_MARK_NONEXISTING_GLYPHS`, where
    /// 0xFFFF marks a missing glyph.
    pub(crate) fn from_indices(indices: &[u16; GLYPHS.len()]) -> Self {
        let bits = indices.iter().enumerate().filter(|(_, &g)| g != 0xFFFF).fold(0, |a, (i, _)| a | 1 << i);
        Self(bits)
    }

    pub(crate) fn has(self, cp: u16) -> bool {
        GLYPHS.iter().position(|&g| g == cp).is_some_and(|i| self.0 & 1 << i != 0)
    }

    pub(crate) fn count(self) -> u32 {
        self.0.count_ones()
    }
}

/// Whether Segoe Fluent Icons (`fluent`) serves better than Segoe MDL2 Assets (`mdl2`): it
/// does unless MDL2 draws strictly more of the status glyphs.
pub(crate) fn prefer_fluent(fluent: Cover, mdl2: Cover) -> bool {
    fluent.count() >= mdl2.count()
}

/// What a cell draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Draw {
    Glyph(u16),
    /// The icon font cannot draw the glyph: a short label in the bar font.
    Label(&'static str),
}

/// The drawing for `item` showing `cp` with a font covering `cover`. A missing VolumeDisabled
/// (MDL2 has none) falls back to Mute; anything else missing becomes the item's label.
pub(crate) fn resolve(item: StatusItem, cp: u16, cover: Cover) -> Draw {
    if cover.has(cp) {
        Draw::Glyph(cp)
    } else if cp == cp::VOLUME_DISABLED && cover.has(cp::MUTE) {
        Draw::Glyph(cp::MUTE)
    } else {
        Draw::Label(label(item))
    }
}

fn label(item: StatusItem) -> &'static str {
    match item {
        StatusItem::Volume => "Vol",
        StatusItem::Network => "Net",
        StatusItem::Battery => "Bat",
        StatusItem::Notifications => "N",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status_glyph::{glyph, Status};

    fn cover_without(missing: &[u16]) -> Cover {
        Cover::from_indices(&GLYPHS.map(|g| if missing.contains(&g) { 0xFFFF } else { 1 }))
    }

    #[test]
    fn mdl2_volume_disabled_falls_back_to_mute() {
        let mdl2 = cover_without(&[cp::VOLUME_DISABLED]);
        assert_eq!(resolve(StatusItem::Volume, cp::VOLUME_DISABLED, mdl2), Draw::Glyph(cp::MUTE));
        assert_eq!(resolve(StatusItem::Volume, cp::VOLUME_DISABLED, Cover::ALL), Draw::Glyph(cp::VOLUME_DISABLED));
        assert_eq!(resolve(StatusItem::Volume, 0xE994, mdl2), Draw::Glyph(0xE994));
    }

    #[test]
    fn missing_glyphs_draw_labels() {
        let none = Cover::default();
        let labels = StatusItem::ALL.map(|item| resolve(item, glyph(item, &Status::default()), none));
        assert_eq!(labels, ["Vol", "Net", "Bat", "N"].map(Draw::Label));
        // Neither VolumeDisabled nor Mute: the label.
        let no_mute = cover_without(&[cp::VOLUME_DISABLED, cp::MUTE]);
        assert_eq!(resolve(StatusItem::Volume, cp::VOLUME_DISABLED, no_mute), Draw::Label("Vol"));
    }

    #[test]
    fn face_choice_counts_drawable_glyphs() {
        assert_eq!(Cover::ALL.count(), GLYPHS.len() as u32);
        let mdl2 = cover_without(&[cp::VOLUME_DISABLED]);
        assert!(prefer_fluent(Cover::ALL, mdl2));
        // Fluent missing (a substituted face draws none of them): MDL2 wins.
        assert!(!prefer_fluent(Cover::default(), mdl2));
        // Neither installed: stay on the first, every cell draws its label.
        assert!(prefer_fluent(Cover::default(), Cover::default()));
    }
}
