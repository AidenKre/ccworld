//! Which sessions of the history may have changed since a snapshot of it was made, so that the
//! next snapshot copies those and shares the rest.
//!
//! Must not know: how the history is read or shown. A set that names too much is harmless,
//! one that names too little makes a snapshot wrong, so each caller marks everything it may
//! have changed.

use std::collections::BTreeSet;

/// The sessions that may differ from the last snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Touched {
    /// Any of them: the history was replaced, or old hours were folded into days.
    All,
    /// These, by id, and no others.
    Sessions(BTreeSet<String>),
}

impl Default for Touched {
    fn default() -> Touched {
        Touched::Sessions(BTreeSet::new())
    }
}

impl Touched {
    /// Names `session`.
    pub fn mark(&mut self, session: &str) {
        if let Touched::Sessions(held) = self
            && !held.contains(session)
        {
            held.insert(session.to_owned());
        }
    }

    /// Names every one of `sessions`.
    pub fn mark_all<'a>(&mut self, sessions: impl IntoIterator<Item = &'a String>) {
        for session in sessions {
            self.mark(session);
        }
    }

    /// What `self` and `other` name together.
    #[must_use]
    pub fn and(self, other: Touched) -> Touched {
        match (self, other) {
            (Touched::Sessions(mut a), Touched::Sessions(b)) => {
                a.extend(b);
                Touched::Sessions(a)
            }
            _ => Touched::All,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(ids: &[&str]) -> Touched {
        let mut touched = Touched::default();
        for id in ids {
            touched.mark(id);
        }
        touched
    }

    #[test]
    fn a_session_is_named_once_and_all_names_every_one() {
        let mut touched = of(&["a", "b", "a"]);
        assert_eq!(touched, of(&["b", "a"]));
        touched.mark_all(&["c".to_owned(), "a".to_owned()]);
        assert_eq!(touched, of(&["a", "b", "c"]));
        let mut all = Touched::All;
        all.mark("x");
        assert_eq!(all, Touched::All);
    }

    #[test]
    fn two_sets_together_name_both_and_all_swallows_the_rest() {
        assert_eq!(of(&["a"]).and(of(&["b"])), of(&["a", "b"]));
        assert_eq!(of(&["a"]).and(Touched::All), Touched::All);
        assert_eq!(Touched::All.and(of(&["a"])), Touched::All);
        assert_eq!(Touched::default(), of(&[]));
    }
}
