//! Tests for the periodic liveness probe that is asked and collected later.

use super::*;

/// What a probe answers: `None` when it could not run.
type Starts = Option<BTreeMap<u32, u64>>;

/// An `ask` the test answers by hand.
#[derive(Clone, Default)]
struct Aside {
    /// Probes started.
    asked: Rc<Cell<u32>>,
    /// Probes dropped, answered or not.
    dropped: Rc<Cell<u32>>,
    /// The answer to hand to whoever asks next, if there is one.
    answer: Rc<RefCell<Option<Starts>>>,
}

/// Counts the drop of the probe that holds it.
struct Ends(Rc<Cell<u32>>);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

impl Aside {
    fn on(&self, sources: &mut Sources) {
        let me = self.clone();
        sources.ask_aside(Box::new(move |_, _| {
            me.asked.set(me.asked.get() + 1);
            let (answer, ends) = (Rc::clone(&me.answer), Ends(Rc::clone(&me.dropped)));
            Box::new(move || {
                let _held = &ends;
                answer.borrow_mut().take()
            })
        }));
    }

    /// From now the probe asked says that exactly `pids` exist.
    fn finds(&self, pids: &[u32]) {
        let starts = pids.iter().map(|&p| (p, STARTED_MS / 1000)).collect();
        *self.answer.borrow_mut() = Some(Some(starts));
    }

    /// From now the probe asked says that it could not run.
    fn fails(&self) {
        *self.answer.borrow_mut() = Some(None);
    }
}

/// One live session, polled once, with the periodic probes asked aside.
fn started(r: &Rig) -> (Sources, Aside) {
    r.session(11, "s1", true);
    let mut s = r.sources(false);
    let aside = Aside::default();
    aside.on(&mut s);
    s.poll(NOW);
    (s, aside)
}

#[test]
fn the_periodic_probe_is_not_waited_for_and_its_answer_is_taken_on_a_later_poll() {
    let r = rig();
    let (mut s, aside) = started(&r);
    assert_eq!(
        (r.calls.get(), aside.asked.get()),
        (1, 0),
        "the first waits"
    );

    let snap = s.poll(NOW + 10_000);
    assert_eq!((r.calls.get(), aside.asked.get()), (1, 1));
    assert_eq!(pids(&snap), BTreeSet::from([11]), "the last answer stands");
    assert_eq!(pids(&s.poll(NOW + 10_200)), BTreeSet::from([11]));
    assert_eq!(aside.dropped.get(), 0, "an unanswered probe is kept");

    aside.finds(&[]);
    let snap = s.poll(NOW + 10_400);
    assert!(pids(&snap).is_empty() && snap.sessions.is_empty());
    assert_eq!((aside.asked.get(), aside.dropped.get()), (1, 1));
}

#[test]
fn over_a_minute_of_ticks_probes_are_asked_as_often_as_before() {
    let r = rig();
    let (mut s, aside) = started(&r);
    for tick in 1..300 {
        aside.finds(&[11]);
        s.poll(NOW + tick * 200);
    }
    assert_eq!((r.calls.get(), aside.asked.get()), (1, 5));
}

#[test]
fn a_new_session_is_still_probed_at_once_and_the_older_question_is_dropped() {
    let r = rig();
    let (mut s, aside) = started(&r);
    s.poll(NOW + 10_000);
    r.session(12, "s2", true);
    // An answer from before the new session was there would call it dead.
    aside.finds(&[11]);
    let snap = s.poll(NOW + 11_000);
    assert_eq!(r.calls.get(), 2);
    assert_eq!(pids(&snap), BTreeSet::from([11, 12]));
    assert_eq!(aside.dropped.get(), 1);
    assert_eq!(pids(&s.poll(NOW + 11_200)), BTreeSet::from([11, 12]));
}

#[test]
fn a_session_end_is_still_probed_at_once() {
    let r = rig();
    r.event("s1", "Start", None);
    let (mut s, aside) = started(&r);
    r.alive.borrow_mut().clear();
    r.event("s1", "SessionEnd", None);
    assert!(pids(&s.poll(NOW + 200)).is_empty());
    assert_eq!((r.calls.get(), aside.asked.get()), (2, 0));
}

#[test]
fn probes_asked_aside_that_keep_failing_stop_showing_sessions() {
    let r = rig();
    let (mut s, aside) = started(&r);
    for n in 1..=3 {
        s.poll(NOW + n * 10_000);
        aside.fails();
        let snap = s.poll(NOW + n * 10_000 + 200);
        assert!(s.probe_failed());
        assert_eq!(pids(&snap).is_empty(), n == 3, "failure {n}");
        assert!(snap.dead.is_empty(), "no answer says who is dead");
    }
}

#[test]
fn a_question_still_open_ends_with_the_sources() {
    let r = rig();
    let (mut s, aside) = started(&r);
    s.poll(NOW + 10_000);
    drop(s);
    assert_eq!(aside.dropped.get(), 1);
}
