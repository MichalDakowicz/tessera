use std::cell::RefCell;

use super::*;

/// Records each post and answers with `ok`.
struct Posts {
    sent: RefCell<Vec<(isize, usize, isize)>>,
}

impl Posts {
    fn new() -> Self {
        Self { sent: RefCell::new(vec![]) }
    }

    fn post(&self, ok: bool) -> impl FnOnce(isize, WPARAM, LPARAM) -> bool + '_ {
        move |bar, w, l| {
            self.sent.borrow_mut().push((bar, w.0, l.0));
            ok
        }
    }

    fn count(&self) -> usize {
        self.sent.borrow().len()
    }
}

fn live(source: Source) -> (Signal, Sink) {
    let s = Signal::new();
    s.set_bar(42);
    let sink = s.renew(source);
    (s, sink)
}

fn wake(sink: Sink) -> (WPARAM, LPARAM) {
    (WPARAM(sink.source as usize), LPARAM(sink.generation as isize))
}

#[test]
fn a_burst_of_callbacks_queues_one_wake_with_every_bit() {
    let (s, sink) = live(Source::Volume);
    let p = Posts::new();
    for bit in [1, 2, 1, 4] {
        s.raise(sink, bit, p.post(true));
    }
    assert_eq!(*p.sent.borrow(), vec![(42, 0, 1)]);
    let (w, l) = wake(sink);
    assert_eq!(s.take(w, l), Some((Source::Volume, 7)));
}

#[test]
fn a_change_during_the_read_wakes_again() {
    let (s, sink) = live(Source::Network);
    let p = Posts::new();
    s.raise(sink, 1, p.post(true));
    let (w, l) = wake(sink);
    assert_eq!(s.take(w, l), Some((Source::Network, 1)));
    // The gate was released before the read, so this queues the next wake.
    s.raise(sink, 2, p.post(true));
    assert_eq!(p.count(), 2);
    assert_eq!(s.take(w, l), Some((Source::Network, 2)));
}

#[test]
fn sources_have_their_own_gates() {
    let s = Signal::new();
    s.set_bar(42);
    let (a, b) = (s.renew(Source::Volume), s.renew(Source::Power));
    let p = Posts::new();
    s.raise(a, 1, p.post(true));
    s.raise(b, 1, p.post(true));
    assert_eq!(p.count(), 2);
}

#[test]
fn a_failed_post_keeps_the_bits_and_lets_the_next_event_post() {
    let (s, sink) = live(Source::Volume);
    let p = Posts::new();
    s.raise(sink, 1, p.post(false));
    s.raise(sink, 2, p.post(true));
    assert_eq!(p.count(), 2);
    let (w, l) = wake(sink);
    assert_eq!(s.take(w, l), Some((Source::Volume, 3)));
}

#[test]
fn no_bar_posts_nothing_and_keeps_the_gate_open() {
    let s = Signal::new();
    let sink = s.renew(Source::Power);
    let p = Posts::new();
    s.raise(sink, 1, p.post(true));
    assert_eq!(p.count(), 0);
    s.set_bar(7);
    s.raise(sink, 2, p.post(true));
    assert_eq!(*p.sent.borrow(), vec![(7, 2, 1)]);
}

#[test]
fn a_retired_sink_neither_posts_nor_marks_the_new_generation() {
    let (s, old) = live(Source::Volume);
    let new = s.renew(Source::Volume);
    assert_ne!(old.generation, new.generation);
    let p = Posts::new();
    s.raise(old, 1, p.post(true));
    assert_eq!(p.count(), 0);
    s.raise(new, 2, p.post(true));
    let (w, l) = wake(new);
    assert_eq!(s.take(w, l), Some((Source::Volume, 2)));
}

#[test]
fn a_wake_queued_before_renewal_is_ignored_and_frees_nothing() {
    let (s, old) = live(Source::Network);
    let p = Posts::new();
    s.raise(old, 1, p.post(true));
    let new = s.renew(Source::Network);
    let (w, l) = wake(old);
    assert_eq!(s.take(w, l), None);
    // Renewal released the old gate: the new generation posts straight away.
    s.raise(new, 4, p.post(true));
    assert_eq!(p.count(), 2);
    let (w, l) = wake(new);
    assert_eq!(s.take(w, l), Some((Source::Network, 4)));
}

#[test]
fn a_second_wake_with_nothing_new_reads_nothing() {
    let (s, sink) = live(Source::Volume);
    let p = Posts::new();
    s.raise(sink, 1, p.post(true));
    let (w, l) = wake(sink);
    assert_eq!(s.take(w, l), Some((Source::Volume, 1)));
    assert_eq!(s.take(w, l), None);
}

#[test]
fn a_sink_retired_mid_raise_leaves_no_bits_in_the_next_generation() {
    use std::sync::atomic::AtomicBool;
    static S: Signal = Signal::new();
    static DONE: AtomicBool = AtomicBool::new(false);
    let bit = |generation: u32| 1 << (generation % 31);
    S.set_bar(1);
    S.renew(Source::Network);
    // A callback thread raising whichever generation it last saw, with a bit naming it.
    let raiser = std::thread::spawn(move || {
        while !DONE.load(Ordering::Acquire) {
            let generation = S.generation(Source::Network);
            S.raise(Sink { source: Source::Network, generation }, bit(generation), |_, _, _| true);
        }
    });
    for _ in 0..20_000 {
        let new = S.renew(Source::Network);
        if let Some((_, dirty)) = S.take(wake(new).0, wake(new).1) {
            assert_eq!(dirty & !bit(new.generation), 0, "stale bits in generation {}", new.generation);
        }
    }
    DONE.store(true, Ordering::Release);
    raiser.join().unwrap();
}

#[test]
fn foreign_and_zero_messages_are_ignored() {
    let (s, sink) = live(Source::Volume);
    assert_eq!(s.take(WPARAM(3), LPARAM(1)), None);
    assert_eq!(s.take(WPARAM(0), LPARAM(0)), None);
    assert_eq!(s.take(WPARAM(0), LPARAM(-1)), None);
    assert_eq!(s.take(WPARAM(0), LPARAM(sink.generation as isize + 1)), None);
    // Fresh lines are generation 0, which no sink or message carries.
    assert_eq!(Signal::new().take(WPARAM(1), LPARAM(0)), None);
}

#[test]
fn generations_skip_zero_when_they_wrap() {
    let s = Signal::new();
    s.lines[0].store(idle(u32::MAX), Ordering::Release);
    assert_eq!(s.renew(Source::Volume).generation, 1);
}

/// A COM sink built with `#[implement]`, as the audio and network sinks are, signalling from
/// the thread the call arrives on.
mod com {
    use super::super::*;
    use windows::core::{implement, interface, IUnknown, IUnknown_Vtbl, HRESULT};

    #[interface("6f3c3a1e-58d4-4d43-9a57-6a1e0c2d9b10")]
    unsafe trait ITestChanged: IUnknown {
        fn changed(&self) -> HRESULT;
    }

    static SEEN: Signal = Signal::new();

    #[implement(ITestChanged)]
    struct TestSink(Sink);

    impl ITestChanged_Impl for TestSink_Impl {
        unsafe fn changed(&self) -> HRESULT {
            SEEN.raise(self.0, 1, |_, _, _| true);
            HRESULT(0)
        }
    }

    #[test]
    fn a_callback_on_another_thread_reaches_the_ui_line() {
        SEEN.set_bar(1);
        let sink = SEEN.renew(Source::Volume);
        std::thread::spawn(move || {
            let i: ITestChanged = TestSink(sink).into();
            // SAFETY: `i` is a live object made on this thread.
            unsafe { i.changed() }.ok()
        })
        .join()
        .unwrap()
        .unwrap();
        let (w, l) = (WPARAM(0), LPARAM(sink.generation as isize));
        assert_eq!(SEEN.take(w, l), Some((Source::Volume, 1)));
    }
}
