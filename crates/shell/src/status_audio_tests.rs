use std::cell::RefCell;
use std::rc::Rc;

use super::*;

/// One fake endpoint: its level, mute and whether its reads fail (invalidated).
#[derive(Clone, Copy)]
struct Dev {
    scalar: f32,
    muted: bool,
    dead: bool,
}

#[derive(Default)]
struct World {
    /// The default endpoint's id, if any.
    default: Option<u16>,
    devs: Vec<(u16, Dev)>,
    log: Vec<String>,
    /// Level reads made, failed or not.
    reads: u32,
}

type Shared = Rc<RefCell<World>>;

struct Fake(Shared);

/// A fake registration; dropping it is the unregister.
struct FakeBound(u16, Shared);

impl Drop for FakeBound {
    fn drop(&mut self) {
        self.1.borrow_mut().log.push(format!("unbind {}", self.0));
    }
}

impl World {
    fn dev(&mut self, id: u16) -> &mut Dev {
        &mut self.devs.iter_mut().find(|d| d.0 == id).unwrap().1
    }
}

impl Core for Fake {
    type Device = u16;
    type Bound = FakeBound;

    unsafe fn default(&self) -> Option<(Vec<u16>, u16)> {
        self.0.borrow().default.map(|id| (vec![id], id))
    }

    unsafe fn bind(&self, id: u16) -> Option<FakeBound> {
        self.0.borrow_mut().log.push(format!("bind {id}"));
        Some(FakeBound(id, self.0.clone()))
    }

    unsafe fn level(&self, b: &FakeBound) -> Option<(f32, bool)> {
        let mut w = self.0.borrow_mut();
        w.reads += 1;
        let d = *w.dev(b.0);
        (!d.dead).then_some((d.scalar, d.muted))
    }

    unsafe fn set(&self, b: &FakeBound, scalar: f32) {
        let mut w = self.0.borrow_mut();
        w.log.push(format!("set {} {scalar:.2}", b.0));
        w.dev(b.0).scalar = scalar;
    }
}

const LIVE: Dev = Dev { scalar: 0.45, muted: false, dead: false };

fn audio(default: Option<u16>, devs: &[(u16, Dev)]) -> (Audio<Fake>, Shared) {
    let w: Shared = Rc::new(RefCell::new(World { default, devs: devs.to_vec(), log: vec![], reads: 0 }));
    (Audio::new(Fake(w.clone())), w)
}

fn take_log(w: &Shared) -> Vec<String> {
    std::mem::take(&mut w.borrow_mut().log)
}

fn live(percent: u8, muted: bool) -> Volume {
    Volume::Live { percent, muted }
}

#[test]
fn the_seed_read_binds_the_default_endpoint() {
    let (mut a, w) = audio(Some(1), &[(1, LIVE)]);
    assert_eq!(unsafe { a.volume(crate::status_watch::ALL_DIRTY) }, live(45, false));
    assert_eq!(take_log(&w), ["bind 1"]);
    // A level change only reads; the binding stays.
    w.borrow_mut().dev(1).muted = true;
    assert_eq!(unsafe { a.volume(LEVEL) }, live(45, true));
    assert!(take_log(&w).is_empty());
}

#[test]
fn a_binding_wake_for_the_same_endpoint_keeps_its_registration() {
    let (mut a, w) = audio(Some(1), &[(1, LIVE)]);
    unsafe { a.volume(BINDING) };
    take_log(&w);
    unsafe { a.volume(BINDING | LEVEL) };
    assert!(take_log(&w).is_empty());
}

#[test]
fn an_endpoint_switch_unregisters_the_old_endpoint_before_binding_the_new() {
    let headset = Dev { scalar: 0.2, muted: false, dead: false };
    let (mut a, w) = audio(Some(1), &[(1, LIVE), (2, headset)]);
    unsafe { a.volume(BINDING) };
    take_log(&w);
    w.borrow_mut().default = Some(2);
    assert_eq!(unsafe { a.volume(BINDING) }, live(20, false));
    assert_eq!(take_log(&w), ["unbind 1", "bind 2"]);
}

#[test]
fn losing_the_last_endpoint_shows_unavailable_and_a_new_default_restores_it() {
    let (mut a, w) = audio(Some(1), &[(1, LIVE)]);
    unsafe { a.volume(BINDING) };
    w.borrow_mut().default = None;
    assert_eq!(unsafe { a.volume(BINDING) }, Volume::Unavailable);
    assert_eq!(take_log(&w), ["bind 1", "unbind 1"]);
    w.borrow_mut().default = Some(1);
    assert_eq!(unsafe { a.volume(BINDING) }, live(45, false));
}

#[test]
fn an_invalidated_endpoint_rebinds_once_on_a_failed_read() {
    let (mut a, w) = audio(Some(1), &[(1, LIVE)]);
    unsafe { a.volume(BINDING) };
    take_log(&w);
    w.borrow_mut().dev(1).dead = true;
    assert_eq!(unsafe { a.volume(LEVEL) }, Volume::Unavailable);
    assert_eq!(take_log(&w), ["unbind 1", "bind 1"]);
    // Back from a service restart: the next read recovers on the new registration.
    w.borrow_mut().dev(1).dead = false;
    assert_eq!(unsafe { a.volume(LEVEL) }, live(45, false));
}

#[test]
fn the_wheel_moves_the_level_and_keeps_mute() {
    let muted = Dev { muted: true, ..LIVE };
    let (mut a, w) = audio(Some(1), &[(1, muted)]);
    unsafe { a.volume(BINDING) };
    take_log(&w);
    assert_eq!(unsafe { a.nudge(1) }, live(47, true));
    assert_eq!(unsafe { a.nudge(-3) }, live(41, true));
    assert_eq!(take_log(&w), ["set 1 0.47", "set 1 0.41"]);
}

#[test]
fn the_wheel_clamps_at_both_ends() {
    let (mut a, w) = audio(Some(1), &[(1, Dev { scalar: 0.99, ..LIVE })]);
    unsafe { a.volume(BINDING) };
    assert_eq!(unsafe { a.nudge(5) }, live(100, false));
    assert_eq!(unsafe { a.nudge(-80) }, live(0, false));
    assert_eq!(take_log(&w)[1..], ["set 1 1.00", "set 1 0.00"]);
}

#[test]
fn the_wheel_without_an_endpoint_is_dropped_but_retries_the_binding() {
    let (mut a, w) = audio(None, &[(1, LIVE)]);
    assert_eq!(unsafe { a.volume(BINDING) }, Volume::Unavailable);
    w.borrow_mut().default = Some(1);
    // The endpoint is found, but the detent is not applied to it.
    assert_eq!(unsafe { a.nudge(2) }, live(45, false));
    assert_eq!(take_log(&w), ["bind 1"]);
}

#[test]
fn a_wheel_on_an_invalidated_endpoint_rebinds_and_reads_once() {
    let (mut a, w) = audio(Some(1), &[(1, LIVE)]);
    unsafe { a.volume(BINDING) };
    take_log(&w);
    w.borrow_mut().dev(1).dead = true;
    w.borrow_mut().reads = 0;
    assert_eq!(unsafe { a.nudge(1) }, Volume::Unavailable);
    // One failed read before the rebind and one after; no detent reaches either endpoint.
    assert_eq!((take_log(&w), w.borrow().reads), (vec!["unbind 1".to_string(), "bind 1".into()], 2));
}
