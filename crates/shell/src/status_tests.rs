use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::status_glyph::{Battery, Status, Volume};
use crate::status_layout::StatusItem;
use crate::status_publish::{font_op, store, FontOp};
use crate::status_signal::Signal;
use crate::status_watch::{Reading, Watch};

type Log = Rc<RefCell<Vec<String>>>;

/// A registration that logs its reads and, when dropped, whether its generation was already
/// retired (a late callback could then no longer wake the bar).
struct Fake {
    signal: &'static Signal,
    sink: Sink,
    log: Log,
}

impl Watch for Fake {
    unsafe fn read(&mut self, dirty: u32) -> Reading {
        self.log.borrow_mut().push(format!("read {:?} {dirty:#x}", self.sink.source));
        Reading::Volume(Volume::Live { percent: 50, muted: false })
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let retired = self.signal.generation(self.sink.source) != self.sink.generation;
        self.log.borrow_mut().push(format!("drop {:?} retired={retired}", self.sink.source));
    }
}

fn setup() -> (&'static Signal, Watches, Log) {
    let signal: &'static Signal = Box::leak(Box::new(Signal::new()));
    (signal, Watches::new(signal), Log::default())
}

fn fake(signal: &'static Signal, sink: Sink, log: &Log) -> Option<Boxed> {
    Some(Box::new(Fake { signal, sink, log: log.clone() }))
}

fn cfg(volume: bool, network: bool, battery: bool, notifications: bool) -> tessera_core::Status {
    tessera_core::Status { volume, network, battery, notifications }
}

#[test]
fn shutdown_after_partial_setup_retires_every_source_before_unregistering() {
    let (signal, mut w, log) = setup();
    let v = w.begin(Source::Volume);
    assert!(w.install(v, fake(signal, v, &log)).is_none());
    // Network failed to register: its sink is retired at once.
    let n = w.begin(Source::Network);
    assert!(w.install(n, None).is_none());
    assert_ne!(signal.generation(Source::Network), n.generation);
    assert!(w.is_live(Source::Volume) && !w.is_live(Source::Network) && !w.is_live(Source::Power));
    let before = Source::ALL.map(|s| signal.generation(s));
    drop(w.stop_all());
    assert_eq!(*log.borrow(), ["drop Volume retired=true"]);
    assert!(Source::ALL.iter().all(|&s| signal.generation(s) != before[s as usize]));
    assert!(!w.is_live(Source::Volume));
}

#[test]
fn disabling_retires_the_generation_before_the_watch_drops() {
    let (signal, mut w, log) = setup();
    let p = w.begin(Source::Power);
    w.install(p, fake(signal, p, &log));
    drop(w.detach(Source::Power));
    assert_eq!(*log.borrow(), ["drop Power retired=true"]);
    // Enabled again: a fresh generation, so the old sink's wakes stay stale.
    let again = w.begin(Source::Power);
    assert_ne!(again.generation, p.generation);
}

#[test]
fn a_read_whose_source_was_disabled_meanwhile_comes_back_stale() {
    let (signal, mut w, log) = setup();
    let v = w.begin(Source::Volume);
    w.install(v, fake(signal, v, &log));
    let (mut lent, generation) = w.lend(Source::Volume).unwrap();
    // SAFETY: a fake read makes no Windows calls.
    let _ = unsafe { lent.read(ALL_DIRTY) };
    // A nested reload disabled and enabled the source while the read pumped.
    assert!(w.detach(Source::Volume).is_none());
    let v2 = w.begin(Source::Volume);
    assert!(w.install(v2, fake(signal, v2, &log)).is_none());
    let stale = w.restore(Source::Volume, lent, generation).err();
    assert!(stale.is_some());
    drop(stale);
    assert!(w.is_live(Source::Volume));
    assert_eq!(log.borrow().last().unwrap(), "drop Volume retired=true");
}

#[test]
fn a_current_read_puts_its_watch_back() {
    let (signal, mut w, log) = setup();
    let v = w.begin(Source::Volume);
    w.install(v, fake(signal, v, &log));
    let (lent, generation) = w.lend(Source::Volume).unwrap();
    assert!(!w.is_live(Source::Volume));
    assert!(w.restore(Source::Volume, lent, generation).is_ok());
    assert!(w.is_live(Source::Volume));
    assert!(log.borrow().is_empty());
}

#[test]
fn a_registration_that_lost_to_a_newer_one_is_handed_back() {
    let (signal, mut w, log) = setup();
    let old = w.begin(Source::Network);
    let new = w.begin(Source::Network);
    assert!(w.install(new, fake(signal, new, &log)).is_none());
    assert!(w.install(old, fake(signal, old, &log)).is_some());
    assert!(w.is_live(Source::Network));
}

#[test]
fn notifications_need_no_source_and_the_rest_need_a_live_one() {
    let all = cfg(true, true, true, true);
    let none = Live::default();
    assert_eq!(effective(&all, none), StatusMask::EMPTY.with(StatusItem::Notifications));
    let up = Live { volume: true, network: true, battery: true };
    assert_eq!(effective(&all, up).len(), 4);
    assert_eq!(effective(&cfg(false, true, false, false), up), StatusMask::EMPTY.with(StatusItem::Network));
    assert_eq!(effective(&cfg(false, false, false, false), up), StatusMask::EMPTY);
}

#[test]
fn audio_and_network_are_watched_only_on_an_sta() {
    let all = cfg(true, true, true, true);
    assert_eq!(wanted(&all, true), [true, true, true]);
    assert_eq!(wanted(&all, false), [false, false, true]);
    assert_eq!(wanted(&cfg(false, true, false, true), true), [false, true, false]);
}

#[test]
fn the_glyph_font_follows_the_mask() {
    assert_eq!(font_op(true, false), FontOp::Make);
    assert_eq!(font_op(false, true), FontOp::Free);
    assert_eq!(font_op(true, true), FontOp::Keep);
    assert_eq!(font_op(false, false), FontOp::Keep);
}

#[test]
fn an_unchanged_read_repaints_nothing() {
    let mut s = Status::default();
    let v = Reading::Volume(Volume::Live { percent: 10, muted: true });
    assert_eq!(store(&mut s, v.clone()), Some(StatusItem::Volume));
    assert_eq!(store(&mut s, v), None);
    let n = |name: &str| Reading::Network(crate::status_glyph::Network::Disconnected, name.into());
    assert_eq!(store(&mut s, n("")), Some(StatusItem::Network));
    assert_eq!(store(&mut s, n("home")), Some(StatusItem::Network));
    assert_eq!(store(&mut s, n("home")), None);
    let b = Battery { percent: Some(64), ..Battery::default() };
    assert_eq!(store(&mut s, Reading::Battery(Some(b))), Some(StatusItem::Battery));
    assert_eq!(store(&mut s, Reading::Battery(None)), Some(StatusItem::Battery));
    assert_eq!(s.battery, Battery::default());
}
