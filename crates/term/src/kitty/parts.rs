//! What the terminal is started with, and the parts of the real one.
//!
//! Must not know: what is done with them.

use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;
use std::time::Duration;

use super::{Incoming, PROBE_TIMEOUT, register_signals};
use crate::tty::Runner;

/// What `Kitty::start` needs, so that tests can hand in fakes for every piece.
pub struct Parts {
    /// Where escape bytes go: the terminal.
    pub out: Box<dyn Write + Send>,
    /// Standard input's bytes and remote answers.
    pub incoming: mpsc::Receiver<Incoming>,
    /// Runs `stty`.
    pub runner: Box<dyn Runner>,
    /// How long to wait for the answers to the text-size probe.
    pub probe_timeout: Duration,
    /// Holds the number of the latest termination signal, 0 until one arrives; see
    /// `register_signals`.
    pub signalled: Arc<AtomicUsize>,
}

impl Parts {
    /// Parts writing to standard output, with `PROBE_TIMEOUT`, whose `signalled` number is set
    /// by SIGTERM, SIGHUP and SIGQUIT from here on (`register_signals`). Fails when a handler
    /// cannot be installed.
    pub fn stdout(
        incoming: mpsc::Receiver<Incoming>,
        runner: Box<dyn Runner>,
    ) -> io::Result<Parts> {
        let signalled = Arc::default();
        register_signals(&signalled)?;
        // A descriptor of its own: `io::stdout` has a lock, which the thread that called
        // holds for as long as the program runs.
        let out = File::from(io::stdout().as_fd().try_clone_to_owned()?);
        Ok(Parts {
            out: Box::new(out),
            incoming,
            runner,
            probe_timeout: PROBE_TIMEOUT,
            signalled,
        })
    }
}
