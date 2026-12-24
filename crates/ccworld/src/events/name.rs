//! The name of a hook event as a type, so that a rule cannot misspell one.
//!
//! Must not know: what any event does to a session.

/// Lists every known name once, for the variant, the parse and the spelling.
macro_rules! hook_events {
    ($($name:ident),* $(,)?) => {
        /// A hook event by name. A name ccworld does not know is kept as written in
        /// [`HookEvent::Other`], so a newer Claude Code's line is carried and not lost.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum HookEvent {
            $(
                #[doc = concat!("`", stringify!($name), "`")]
                $name,
            )*
            /// Any other name.
            Other(Box<str>),
        }

        impl HookEvent {
            /// The name as Claude Code writes it.
            #[must_use]
            pub fn name(&self) -> &str {
                match self {
                    $(HookEvent::$name => stringify!($name),)*
                    HookEvent::Other(name) => name,
                }
            }
        }

        impl From<&str> for HookEvent {
            fn from(name: &str) -> HookEvent {
                match name {
                    $(n if n == stringify!($name) => HookEvent::$name,)*
                    other => HookEvent::Other(other.into()),
                }
            }
        }
    };
}

hook_events!(
    SessionStart,
    SessionEnd,
    UserPromptSubmit,
    PreToolUse,
    PermissionRequest,
    PostToolUse,
    PostToolUseFailure,
    Notification,
    Stop,
    StopFailure,
    Interrupt,
    SubagentStart,
    SubagentStop,
    PreCompact,
    PostCompact,
);

impl Default for HookEvent {
    fn default() -> HookEvent {
        HookEvent::Other("".into())
    }
}

#[cfg(test)]
mod tests {
    use super::HookEvent;
    use crate::claude::settings::{HOOK_EVENTS, LATER_EVENTS};

    #[test]
    fn every_installed_event_has_a_variant_that_spells_it() {
        for (name, _) in HOOK_EVENTS.into_iter().chain(LATER_EVENTS) {
            let event = HookEvent::from(name);
            assert!(!matches!(event, HookEvent::Other(_)), "{name}");
            assert_eq!(event.name(), name);
        }
        assert_eq!(HookEvent::from("Stop"), HookEvent::Stop);
        assert_eq!(HookEvent::from("StopFailure"), HookEvent::StopFailure);
    }

    #[test]
    fn an_unknown_name_is_kept_as_written() {
        let event = HookEvent::from("stop");
        assert_eq!(event, HookEvent::Other("stop".into()));
        assert_eq!(event.name(), "stop");
        assert_eq!(HookEvent::default().name(), "");
    }
}
