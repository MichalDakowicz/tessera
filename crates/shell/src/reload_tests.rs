use super::*;

#[test]
fn next_generation_wraps() {
    assert_eq!(next_generation(0), 1);
    assert_eq!(next_generation(u64::MAX), 0);
}

#[test]
fn replace_pins_bumps_generation() {
    with_bar_layout(RECT::default(), |_, _| ());
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let saved_gen = s.pins_generation;
        let (old_pins, old_tiles) = replace_pins(&mut s, vec![], vec![]);
        assert_eq!(s.pins_generation, next_generation(saved_gen));
        assert!(s.layout_cache.get_mut().is_none());
        let _ = replace_pins(&mut s, old_pins, old_tiles);
        s.pins_generation = saved_gen;
    });
}

#[test]
fn same_config_is_no_change() {
    let c = Config::default();
    assert_eq!(diff(&c, &c.clone()), Diff::default());
}

#[test]
fn theme_only_rebuilds_nothing() {
    let a = Config::default();
    let mut b = a.clone();
    b.theme.corner_radius = a.theme.corner_radius.wrapping_add(1);
    assert_eq!(
        diff(&a, &b),
        Diff { changed: true, rebuild_pins: false, redock: false, material: true, relogo: false, restyle: false }
    );
}

#[test]
fn a_new_popover_style_closes_popovers_only_when_it_draws_differently() {
    use tessera_core::PopoverStyle;
    let a = Config::default();
    let mut b = a.clone();
    b.theme.popover_style = PopoverStyle::Compact;
    let d = diff(&a, &b);
    assert!(d.restyle && d.material && !d.rebuild_pins && !d.redock);
    assert!(diff(&b, &a).restyle);
    // An unknown value draws as Windows, so nothing has to close.
    let mut c = a.clone();
    c.theme.popover_style = PopoverStyle::Other("glass".into());
    assert!(!diff(&a, &c).restyle);
    assert!(diff(&b, &c).restyle);
}

#[test]
fn icon_size_rebuilds_and_redocks() {
    let a = Config::default();
    let mut b = a.clone();
    b.taskbar.icon_size = a.taskbar.icon_size.wrapping_add(8);
    assert_eq!(
        diff(&a, &b),
        Diff { changed: true, rebuild_pins: true, redock: true, material: false, relogo: false, restyle: false }
    );
}

#[test]
fn edge_redocks_only() {
    let a = Config::default();
    let mut b = a.clone();
    b.taskbar.position = if a.taskbar.position == Edge::Top { Edge::Left } else { Edge::Top };
    assert_eq!(
        diff(&a, &b),
        Diff { changed: true, rebuild_pins: false, redock: true, material: false, relogo: false, restyle: false }
    );
}

#[test]
fn start_icon_only_redraws_the_logo() {
    let a = Config::default();
    let mut b = a.clone();
    b.taskbar.start_icon = tessera_core::StartIcon::Windows;
    let d = diff(&a, &b);
    assert_eq!(
        d,
        Diff { changed: true, rebuild_pins: false, redock: false, material: false, relogo: true, restyle: false }
    );

    // Unknown icon names render as HiddenT, so switching between them needs no relogo.
    let mut unknown = a.clone();
    unknown.taskbar.start_icon = tessera_core::StartIcon::Other("star".into());
    assert_eq!(diff(&a, &unknown), Diff { changed: true, ..Diff::default() });
}

#[test]
fn hidden_start_skips_and_drops_logo_and_renders_when_shown() {
    let mut hidden = Config::default();
    hidden.taskbar.show_start = false;
    let mut hidden_win = hidden.clone();
    hidden_win.taskbar.start_icon = tessera_core::StartIcon::Windows;
    // Icon change while hidden does not request a logo render.
    assert_eq!(diff(&hidden, &hidden_win), Diff { changed: true, ..Diff::default() });
    // Showing Start again requests a logo render even when size and icon did not change.
    let mut shown = hidden.clone();
    shown.taskbar.show_start = true;
    assert_eq!(diff(&hidden, &shown), Diff { changed: true, relogo: true, ..Diff::default() });

    // Hidden: never renders, drops an existing handle.
    assert_eq!(logo_op(false, false, true, true), LogoOp::Keep);
    assert_eq!(logo_op(false, true, false, false), LogoOp::Drop);
    assert_eq!(logo_op(false, true, true, true), LogoOp::Drop);

    // Visible: renders on first show / missing handle, resize/DPI change, or icon change.
    assert_eq!(logo_op(true, false, false, false), LogoOp::Render);
    assert_eq!(logo_op(true, true, false, false), LogoOp::Keep);
    assert_eq!(logo_op(true, true, true, false), LogoOp::Render);
    assert_eq!(logo_op(true, true, false, true), LogoOp::Render);
}

#[test]
fn grids_and_sync_rebuild_pins() {
    let a = Config::default();
    let mut b = a.clone();
    b.grids.push(Grid {
        name: "x".into(),
        placement: Placement::InTaskbar,
        columns: 1,
        rows: 1,
        slots: vec![Slot::Empty],
    });
    assert_eq!(
        diff(&a, &b),
        Diff { changed: true, rebuild_pins: true, redock: false, material: false, relogo: false, restyle: false }
    );
    let mut c = a.clone();
    c.taskbar.sync_windows_pins = !a.taskbar.sync_windows_pins;
    assert!(diff(&a, &c).rebuild_pins);
}

#[test]
fn material_and_floating_changes() {
    let a = Config::default();
    let mut b = a.clone();
    b.theme.opacity = 60;
    assert_eq!(
        diff(&a, &b),
        Diff { changed: true, rebuild_pins: false, redock: false, material: true, relogo: false, restyle: false }
    );
    let mut c = a.clone();
    c.theme.backdrop = tessera_core::Backdrop::Mica;
    assert!(diff(&a, &c).material && !diff(&a, &c).redock);
    // Colours and light/dark feed the Acrylic tint and the immersive dark attribute.
    let mut d = a.clone();
    d.theme.mode = tessera_core::ThemeMode::Light;
    assert!(diff(&a, &d).material && !diff(&a, &d).redock);
    let mut e = a.clone();
    e.theme.background = Some("#102030".into());
    assert!(diff(&a, &e).material);
    e.theme.foreground = Some("#FFFFFF".into());
    e.theme.accent = "#FF0000".into();
    assert!(diff(&a, &e).material);
    let mut f = a.clone();
    f.taskbar.floating = true;
    assert_eq!(
        diff(&a, &f),
        Diff { changed: true, rebuild_pins: false, redock: true, material: true, relogo: false, restyle: false }
    );
    // Margin matters only while floating.
    let mut m = a.clone();
    m.taskbar.margin = a.taskbar.margin + 4;
    assert!(!diff(&a, &m).redock);
    let mut m2 = f.clone();
    m2.taskbar.margin = f.taskbar.margin + 4;
    assert_eq!(
        diff(&f, &m2),
        Diff { changed: true, rebuild_pins: false, redock: true, material: false, relogo: false, restyle: false }
    );
}
