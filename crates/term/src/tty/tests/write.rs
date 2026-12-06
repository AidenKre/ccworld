//! Tests for `write_all_blocking` and `write_all_within`: writers that are not ready, are
//! interrupted, refuse or take nothing.

use crate::tty::{write_all_blocking, write_all_within};
use std::io;
use std::time::{Duration, Instant};

/// Takes at most two bytes on every second call, and says `WouldBlock` on the calls between;
/// the first flush says it too.
struct Choked {
    got: Vec<u8>,
    calls: u32,
    flushes: u32,
}

impl io::Write for Choked {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.calls % 2 == 1 {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        let n = buf.len().min(2);
        self.got.extend_from_slice(buf.get(..n).unwrap_or_default());
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.flushes == 1 {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        Ok(())
    }
}

#[test]
fn write_all_blocking_finishes_a_write_that_would_block() {
    let mut out = Choked {
        got: Vec::new(),
        calls: 0,
        flushes: 0,
    };
    write_all_blocking(&mut out, b"abcde").unwrap();
    assert_eq!(out.got, b"abcde");
    assert_eq!(out.flushes, 2);
}

/// Fails every write with `kind`.
struct Refuses(io::ErrorKind);

impl io::Write for Refuses {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(self.0))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_all_blocking_reports_other_errors_at_once() {
    let err = write_all_blocking(&mut Refuses(io::ErrorKind::BrokenPipe), b"x").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
}

#[test]
fn write_all_within_gives_up_on_a_write_that_never_unblocks_after_the_deadline() {
    let begun = Instant::now();
    let err = write_all_within(
        &mut Refuses(io::ErrorKind::WouldBlock),
        b"x",
        Duration::from_millis(40),
        Duration::from_millis(1),
    )
    .unwrap_err();
    let took = begun.elapsed();
    assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
    assert!(took >= Duration::from_millis(40), "{took:?}");
    assert!(took < Duration::from_secs(10), "{took:?}");
}

/// Takes one byte per call, and says `WouldBlock` for `pause` first on each call.
struct Slow {
    got: Vec<u8>,
    pause: Duration,
    last: Option<Instant>,
}

impl io::Write for Slow {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let since = self.last.get_or_insert_with(Instant::now);
        if since.elapsed() < self.pause {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        self.last = None;
        self.got.extend_from_slice(buf.get(..1).unwrap_or_default());
        Ok(1)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_all_within_counts_the_deadline_from_the_last_byte_taken() {
    // Five bytes at 60 ms each take longer than the 250 ms limit in all, but never 250 ms
    // without progress.
    let mut out = Slow {
        got: Vec::new(),
        pause: Duration::from_millis(60),
        last: None,
    };
    let (limit, wait) = (Duration::from_millis(250), Duration::from_millis(1));
    write_all_within(&mut out, b"abcde", limit, wait).unwrap();
    assert_eq!(out.got, b"abcde");
}

/// Interrupts the first write and the first flush, then takes everything.
#[derive(Default)]
struct Interrupted {
    got: Vec<u8>,
    writes: u32,
    flushes: u32,
}

impl io::Write for Interrupted {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writes += 1;
        if self.writes == 1 {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        self.got.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.flushes == 1 {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        Ok(())
    }
}

#[test]
fn write_all_blocking_retries_an_interrupted_write_and_flush() {
    let mut out = Interrupted::default();
    write_all_blocking(&mut out, b"abc").unwrap();
    assert_eq!(out.got, b"abc");
    assert_eq!((out.writes, out.flushes), (2, 2));
}

/// Takes no byte and reports none refused.
struct Zero;

impl io::Write for Zero {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Ok(0)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_all_blocking_fails_on_a_write_of_zero_bytes() {
    let err = write_all_blocking(&mut Zero, b"x").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::WriteZero);
}
