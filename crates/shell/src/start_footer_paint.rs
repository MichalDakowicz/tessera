//! Start menu footer fills, glyphs and account painting.

use super::*;

const GEAR: &str = "\u{E713}";
const POWER: &str = "\u{E7E8}";

/// `feet` with the `selected` one last: the gap between buttons can be zero, and a neighbour's
/// fill must not cover the selection's focus ring.
fn paint_order(feet: &[Foot], selected: Option<Foot>) -> impl Iterator<Item = Foot> + '_ {
    let last = feet.iter().copied().filter(move |&f| selected == Some(f));
    feet.iter().copied().filter(move |&f| selected != Some(f)).chain(last)
}

/// The footer buttons' fills: pressed, or hover under the mouse and on the keyboard selection,
/// which also gets the focus ring. All over the footer band. Then the initials circle when the
/// account has no picture.
pub(in super::super) unsafe fn fills(
    g: &mut Option<logo::Round>,
    mem: HDC,
    c: &RECT,
    m: &Metrics,
    s: &State,
    st: &Start,
) {
    let k = &st.look.st.c;
    let acct = acct(s, st, m);
    for f in paint_order(feet(acct), st.foot_sel) {
        let colour = if st.press == Some(Press::Foot(Some(f))) {
            Some(k.band_pressed)
        } else if st.foot_sel == Some(f) || st.foot_hover == Some(f) {
            Some(k.band_hover)
        } else {
            None
        };
        let ring = (st.foot_sel == Some(f)).then(|| (rgb(k.focus_outer), rgb(k.band)));
        start_tiles::item(g, mem, &foot_rect(f, c, m, acct), colour.map(rgb), ring, m);
    }
    if acct > 0 && st.account.as_ref().is_some_and(|a| a.pic.is_none()) {
        let av = avatar_rect(&foot_rect(Foot::Account, c, m, acct), m);
        start_tiles::rfill(g, mem, &av, rgb(k.avatar), None, m.avatar / 2);
    }
}

/// The footer's glyphs, the account picture (or initials) and name, over their fills.
/// `fallback` is the bar's font for this pass, used when the style's fonts could not be made.
pub(in super::super) unsafe fn paint(mem: HDC, c: &RECT, m: &Metrics, s: &State, st: &Start, fallback: HFONT) {
    let look = &st.look;
    let acct = acct(s, st, m);
    SetTextColor(mem, rgb(look.st.c.text));
    SelectObject(mem, pick(look.fonts.glyph, fallback).into());
    let centred = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
    text(mem, GEAR, &mut foot_rect(Foot::Settings, c, m, acct), centred);
    text(mem, POWER, &mut foot_rect(Foot::Power, c, m, acct), centred);
    let Some(a) = st.account.as_ref().filter(|_| acct > 0) else { return };
    let r = foot_rect(Foot::Account, c, m, acct);
    let mut av = avatar_rect(&r, m);
    SelectObject(mem, pick(look.fonts.caption, fallback).into());
    match &a.pic {
        Some(pic) => pic.draw(mem, av.left, av.top),
        None => text(mem, &a.initials, &mut av, centred),
    }
    text(mem, &a.name, &mut name_rect(&r, m), DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_button_paints_last() {
        let all = [Foot::Account, Foot::Settings, Foot::Power];
        let order = |sel| paint_order(&all, sel).collect::<Vec<_>>();
        assert_eq!(order(None), all);
        assert_eq!(order(Some(Foot::Settings)), [Foot::Account, Foot::Power, Foot::Settings]);
        assert_eq!(order(Some(Foot::Power)), all);
    }
}
