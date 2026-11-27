//! Start menu footer geometry: the strip along the bottom of the menu and its two buttons, and
//! the rule for which zone a mouse release acts on. Pure; painting and input live in
//! `start_footer`.

use super::*;

/// A footer button: the tessera settings entry on the left, the power button on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Foot {
    Settings,
    Power,
}

/// The footer strip along the bottom of the client area `c`, under the content.
pub(super) fn footer_rect(c: &RECT, m: &Metrics) -> RECT {
    RECT { left: 0, top: c.bottom - m.foot, right: c.right, bottom: c.bottom }
}

/// Button `f` in the footer, `foot_btn` tall and centred in the strip: settings from the left
/// padding (never past the power button), power a square at the right padding.
pub(super) fn foot_rect(f: Foot, c: &RECT, m: &Metrics) -> RECT {
    let strip = footer_rect(c, m);
    let top = strip.top + (m.foot - m.foot_btn) / 2;
    let power_left = c.right - m.foot_pad - m.foot_btn;
    let (left, right) = match f {
        Foot::Settings => (m.foot_pad, (m.foot_pad + m.settings_w).min(power_left)),
        Foot::Power => (power_left, c.right - m.foot_pad),
    };
    RECT { left, top, right, bottom: top + m.foot_btn }
}

/// The footer button under `p`, if any.
pub(super) fn foot_at(p: POINT, c: &RECT, m: &Metrics) -> Option<Foot> {
    [Foot::Settings, Foot::Power].into_iter().find(|&f| contains(&foot_rect(f, c, m), p))
}

/// Where a left-button press in the menu started: the content above the footer, or the footer
/// strip with the button under it (`None` between the buttons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Press {
    Content,
    Foot(Option<Foot>),
}

/// What a left-button release does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Release {
    Foot(Foot),
    Item(usize),
    Nothing,
}

/// The zone a press at `p` starts in.
pub(super) fn press_at(p: POINT, c: &RECT, m: &Metrics) -> Press {
    if p.y >= footer_rect(c, m).top {
        Press::Foot(foot_at(p, c, m))
    } else {
        Press::Content
    }
}

/// A release acts only in the zone its press started in: a footer button when pressed and
/// released on it, an item under the release when the press was in the content. A release that
/// started on the footer, or with no press recorded (cancelled or lost capture), does nothing.
pub(super) fn release(press: Option<Press>, up_foot: Option<Foot>, up_item: Option<usize>) -> Release {
    match press {
        Some(Press::Foot(Some(f))) if up_foot == Some(f) => Release::Foot(f),
        Some(Press::Content) => up_item.map_or(Release::Nothing, Release::Item),
        _ => Release::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::start_layout::tests::{sample, CLIENT};
    use super::*;
    use crate::popover::Px;
    use tessera_core::WINDOWS;

    #[test]
    fn footer_sits_at_the_bottom_and_shrinks_the_rows() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(footer_rect(&c, &m), RECT { left: 0, top: 662, right: 642, bottom: 726 });
        assert_eq!(foot_rect(Foot::Settings, &c, &m), RECT { left: 52, top: 674, right: 172, bottom: 714 });
        // Power's glyph centre 72 from the right edge, as on Windows.
        let power = foot_rect(Foot::Power, &c, &m);
        assert_eq!(power, RECT { left: 550, top: 674, right: 590, bottom: 714 });
        assert_eq!(c.right - (power.left + power.right) / 2, 72);
        let last = row_rect(max_rows(&c, &m) - 1, &c, &m);
        assert!(last.bottom <= footer_rect(&c, &m).top);
    }

    #[test]
    fn footer_rects_scale_with_dpi() {
        let m = Metrics::new(&Px::new(&WINDOWS.metrics, 120));
        let c = RECT { left: 0, top: 0, right: 803, bottom: 908 };
        assert_eq!(foot_rect(Foot::Settings, &c, &m), RECT { left: 65, top: 843, right: 215, bottom: 893 });
        assert_eq!(foot_rect(Foot::Power, &c, &m), RECT { left: 688, top: 843, right: 738, bottom: 893 });
    }

    #[test]
    fn press_zone_is_footer_strip_or_content() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(press_at(POINT { x: 60, y: 690 }, &c, &m), Press::Foot(Some(Foot::Settings)));
        assert_eq!(press_at(POINT { x: 300, y: 664 }, &c, &m), Press::Foot(None));
        assert_eq!(press_at(POINT { x: 300, y: 661 }, &c, &m), Press::Content);
    }

    #[test]
    fn release_acts_only_in_the_zone_the_press_started_in() {
        use Foot::*;
        let foot = Some(Press::Foot(Some(Settings)));
        assert_eq!(release(foot, Some(Settings), None), Release::Foot(Settings));
        assert_eq!(release(foot, Some(Power), None), Release::Nothing);
        // Pressed on a footer button, released over a tile: consumed.
        assert_eq!(release(foot, None, Some(3)), Release::Nothing);
        assert_eq!(release(Some(Press::Foot(None)), None, Some(3)), Release::Nothing);
        assert_eq!(release(Some(Press::Content), None, Some(3)), Release::Item(3));
        assert_eq!(release(Some(Press::Content), Some(Settings), None), Release::Nothing);
        assert_eq!(release(None, Some(Settings), Some(3)), Release::Nothing);
    }

    #[test]
    fn settings_never_overlaps_power_on_a_narrow_menu() {
        let m = sample();
        let c = RECT { left: 0, top: 0, right: 150, bottom: 400 };
        let (s, p) = (foot_rect(Foot::Settings, &c, &m), foot_rect(Foot::Power, &c, &m));
        assert!(s.right <= p.left);
    }

    #[test]
    fn footer_hit_matches_button_rects() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(foot_at(POINT { x: 52, y: 674 }, &c, &m), Some(Foot::Settings));
        assert_eq!(foot_at(POINT { x: 171, y: 713 }, &c, &m), Some(Foot::Settings));
        assert_eq!(foot_at(POINT { x: 172, y: 690 }, &c, &m), None);
        assert_eq!(foot_at(POINT { x: 589, y: 690 }, &c, &m), Some(Foot::Power));
        assert_eq!(foot_at(POINT { x: 590, y: 690 }, &c, &m), None);
        assert_eq!(foot_at(POINT { x: 560, y: 664 }, &c, &m), None);
    }
}
