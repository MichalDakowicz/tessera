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
    let power_left = c.right - m.pad - m.foot_btn;
    let (left, right) = match f {
        Foot::Settings => (m.pad, (m.pad + m.settings_w).min(power_left)),
        Foot::Power => (power_left, c.right - m.pad),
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
    use super::start_layout::tests::sample;
    use super::*;

    #[test]
    fn footer_sits_at_the_bottom_and_shrinks_the_rows() {
        let m = sample();
        let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
        assert_eq!(footer_rect(&c, &m), RECT { left: 0, top: 596, right: 560, bottom: 660 });
        assert_eq!(foot_rect(Foot::Settings, &c, &m), RECT { left: 16, top: 608, right: 136, bottom: 648 });
        assert_eq!(foot_rect(Foot::Power, &c, &m), RECT { left: 504, top: 608, right: 544, bottom: 648 });
        // (660 - 64 - 68 - 16) / 52: the rows stop above the footer.
        assert_eq!(max_rows(&c, &m), 9);
        let last = row_rect(max_rows(&c, &m) - 1, &c, &m);
        assert!(last.bottom <= footer_rect(&c, &m).top);
    }

    #[test]
    fn footer_rects_scale_with_dpi() {
        let m = Metrics {
            pad: 24,
            edit_h: 54,
            top: 102,
            row: 78,
            tile_w: 156,
            tile_h: 138,
            label: 30,
            foot: 96,
            foot_btn: 60,
            settings_w: 180,
        };
        let c = RECT { left: 0, top: 0, right: 840, bottom: 990 };
        assert_eq!(foot_rect(Foot::Settings, &c, &m), RECT { left: 24, top: 912, right: 204, bottom: 972 });
        assert_eq!(foot_rect(Foot::Power, &c, &m), RECT { left: 756, top: 912, right: 816, bottom: 972 });
    }

    #[test]
    fn press_zone_is_footer_strip_or_content() {
        let m = sample();
        let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
        assert_eq!(press_at(POINT { x: 20, y: 620 }, &c, &m), Press::Foot(Some(Foot::Settings)));
        assert_eq!(press_at(POINT { x: 300, y: 600 }, &c, &m), Press::Foot(None));
        assert_eq!(press_at(POINT { x: 300, y: 595 }, &c, &m), Press::Content);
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
        let m = sample();
        let c = RECT { left: 0, top: 0, right: 560, bottom: 660 };
        assert_eq!(foot_at(POINT { x: 16, y: 608 }, &c, &m), Some(Foot::Settings));
        assert_eq!(foot_at(POINT { x: 135, y: 647 }, &c, &m), Some(Foot::Settings));
        assert_eq!(foot_at(POINT { x: 136, y: 620 }, &c, &m), None);
        assert_eq!(foot_at(POINT { x: 543, y: 620 }, &c, &m), Some(Foot::Power));
        assert_eq!(foot_at(POINT { x: 544, y: 620 }, &c, &m), None);
        assert_eq!(foot_at(POINT { x: 520, y: 600 }, &c, &m), None);
    }
}
