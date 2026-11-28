//! Start menu footer geometry: the strip along the bottom of the menu, the account button on
//! the left and the gear and power buttons on the right, and the rule for which zone a mouse
//! release acts on. Pure; painting and input live in `start_footer`.

use super::*;

/// A footer button, in keyboard order: the account (avatar and name) on the left, then the
/// tessera settings gear and the power button on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Foot {
    Account,
    Settings,
    Power,
}

/// The footer buttons in keyboard order, the account only when it is shown (`acct` > 0).
pub(super) fn feet(acct: i32) -> &'static [Foot] {
    const ALL: [Foot; 3] = [Foot::Account, Foot::Settings, Foot::Power];
    if acct > 0 {
        &ALL
    } else {
        &ALL[1..]
    }
}

/// `foot` when it is among the buttons shown (`order`), else the next shown one after it, as
/// the gear takes the selection of an account a config reload hid. `None` stays `None`.
pub(super) fn shown(foot: Option<Foot>, order: &[Foot]) -> Option<Foot> {
    let f = foot?;
    if order.contains(&f) {
        return Some(f);
    }
    order.iter().copied().find(|&o| o as u8 > f as u8).or(order.last().copied())
}

/// The account button's width for a name `name_w` px wide: inset, avatar, gap, name, inset.
/// 0 (no button) when the account is hidden.
pub(super) fn account_w(name_w: Option<i32>, m: &Metrics) -> i32 {
    name_w.map_or(0, |w| m.user_pad * 3 + m.avatar + w.max(0))
}

/// The footer strip along the bottom of the client area `c`, under the content.
pub(super) fn footer_rect(c: &RECT, m: &Metrics) -> RECT {
    RECT { left: 0, top: c.bottom - m.foot, right: c.right, bottom: c.bottom }
}

/// Button `f` in the footer, `foot_btn` tall and centred in the strip: power a square at the
/// right padding, the gear a square `foot_gap` left of it, the account `acct` wide from the
/// left padding (never past the gear).
pub(super) fn foot_rect(f: Foot, c: &RECT, m: &Metrics, acct: i32) -> RECT {
    let strip = footer_rect(c, m);
    let top = strip.top + (m.foot - m.foot_btn) / 2;
    let power_left = c.right - m.foot_pad - m.foot_btn;
    let gear_left = power_left - m.foot_gap - m.foot_btn;
    let (left, right) = match f {
        Foot::Account => (m.foot_pad, (m.foot_pad + acct).min(gear_left - m.foot_gap).max(m.foot_pad)),
        Foot::Settings => (gear_left, power_left - m.foot_gap),
        Foot::Power => (power_left, c.right - m.foot_pad),
    };
    RECT { left, top, right, bottom: top + m.foot_btn }
}

/// The avatar circle in the account button `r`, `user_pad` from its left, centred vertically.
pub(super) fn avatar_rect(r: &RECT, m: &Metrics) -> RECT {
    let (left, top) = (r.left + m.user_pad, r.top + (r.bottom - r.top - m.avatar) / 2);
    RECT { left, top, right: left + m.avatar, bottom: top + m.avatar }
}

/// The name's text box in the account button `r`, after the avatar.
pub(super) fn name_rect(r: &RECT, m: &Metrics) -> RECT {
    let left = avatar_rect(r, m).right + m.user_pad;
    RECT { left, right: (r.right - m.user_pad).max(left), ..*r }
}

/// The footer button under `p`, if any.
pub(super) fn foot_at(p: POINT, c: &RECT, m: &Metrics, acct: i32) -> Option<Foot> {
    feet(acct).iter().copied().find(|&f| contains(&foot_rect(f, c, m, acct), p))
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
pub(super) fn press_at(p: POINT, c: &RECT, m: &Metrics, acct: i32) -> Press {
    if p.y >= footer_rect(c, m).top {
        Press::Foot(foot_at(p, c, m, acct))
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

    /// An account button for a 60 px name: 12 + 32 + 12 + 60 + 12.
    const ACCT: i32 = 128;

    #[test]
    fn footer_sits_at_the_bottom_and_shrinks_the_rows() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(footer_rect(&c, &m), RECT { left: 0, top: 662, right: 642, bottom: 726 });
        // Power's glyph centre 72 from the right edge, as on Windows; the gear 4 left of it.
        let power = foot_rect(Foot::Power, &c, &m, ACCT);
        assert_eq!(power, RECT { left: 550, top: 674, right: 590, bottom: 714 });
        assert_eq!(c.right - (power.left + power.right) / 2, 72);
        assert_eq!(foot_rect(Foot::Settings, &c, &m, ACCT), RECT { left: 506, top: 674, right: 546, bottom: 714 });
        let last = row_rect(max_rows(&c, &m) - 1, &c, &m);
        assert!(last.bottom <= footer_rect(&c, &m).top);
    }

    #[test]
    fn account_hugs_its_name_and_its_avatar_lines_up_with_the_header() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(account_w(Some(60), &m), ACCT);
        assert_eq!(account_w(None, &m), 0);
        let r = foot_rect(Foot::Account, &c, &m, ACCT);
        assert_eq!(r, RECT { left: 52, top: 674, right: 180, bottom: 714 });
        let av = avatar_rect(&r, &m);
        assert_eq!(av, RECT { left: 64, top: 678, right: 96, bottom: 710 });
        assert_eq!(av.left, m.header_x);
        assert_eq!(name_rect(&r, &m), RECT { left: 108, top: 674, right: 168, bottom: 714 });
    }

    #[test]
    fn footer_rects_scale_with_dpi() {
        let m = Metrics::new(&Px::new(&WINDOWS.metrics, 120));
        let c = RECT { left: 0, top: 0, right: 803, bottom: 908 };
        assert_eq!(foot_rect(Foot::Settings, &c, &m, 0), RECT { left: 633, top: 843, right: 683, bottom: 893 });
        assert_eq!(foot_rect(Foot::Power, &c, &m, 0), RECT { left: 688, top: 843, right: 738, bottom: 893 });
        let av = avatar_rect(&foot_rect(Foot::Account, &c, &m, 200), &m);
        assert_eq!(av, RECT { left: 80, top: 848, right: 120, bottom: 888 });
    }

    #[test]
    fn hidden_account_leaves_the_left_empty() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(feet(0), &[Foot::Settings, Foot::Power]);
        assert_eq!(feet(ACCT), &[Foot::Account, Foot::Settings, Foot::Power]);
        assert_eq!(foot_at(POINT { x: 60, y: 690 }, &c, &m, 0), None);
        assert_eq!(foot_at(POINT { x: 60, y: 690 }, &c, &m, ACCT), Some(Foot::Account));
    }

    #[test]
    fn a_hidden_account_hands_its_selection_to_the_gear() {
        use Foot::*;
        let (with, without) = (feet(ACCT), feet(0));
        assert_eq!(shown(Some(Account), without), Some(Settings));
        assert_eq!(shown(Some(Account), with), Some(Account));
        assert_eq!(shown(Some(Power), without), Some(Power));
        assert_eq!(shown(None, without), None);
    }

    #[test]
    fn press_zone_is_footer_strip_or_content() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(press_at(POINT { x: 60, y: 690 }, &c, &m, ACCT), Press::Foot(Some(Foot::Account)));
        assert_eq!(press_at(POINT { x: 300, y: 664 }, &c, &m, ACCT), Press::Foot(None));
        assert_eq!(press_at(POINT { x: 300, y: 661 }, &c, &m, ACCT), Press::Content);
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
    fn a_long_name_never_overlaps_the_gear() {
        let (m, c) = (sample(), CLIENT);
        let (a, g) = (foot_rect(Foot::Account, &c, &m, 5000), foot_rect(Foot::Settings, &c, &m, 5000));
        assert_eq!(a.right, g.left - m.foot_gap);
        let n = name_rect(&a, &m);
        assert!(n.left < n.right && n.right <= a.right);
    }

    #[test]
    fn footer_hit_matches_button_rects() {
        let (m, c) = (sample(), CLIENT);
        assert_eq!(foot_at(POINT { x: 52, y: 674 }, &c, &m, ACCT), Some(Foot::Account));
        assert_eq!(foot_at(POINT { x: 179, y: 713 }, &c, &m, ACCT), Some(Foot::Account));
        assert_eq!(foot_at(POINT { x: 180, y: 690 }, &c, &m, ACCT), None);
        assert_eq!(foot_at(POINT { x: 506, y: 690 }, &c, &m, ACCT), Some(Foot::Settings));
        assert_eq!(foot_at(POINT { x: 547, y: 690 }, &c, &m, ACCT), None);
        assert_eq!(foot_at(POINT { x: 589, y: 690 }, &c, &m, ACCT), Some(Foot::Power));
        assert_eq!(foot_at(POINT { x: 590, y: 690 }, &c, &m, ACCT), None);
        assert_eq!(foot_at(POINT { x: 560, y: 664 }, &c, &m, ACCT), None);
    }
}
