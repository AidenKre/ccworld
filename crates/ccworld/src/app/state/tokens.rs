//! The token history as the app holds it: the worker that fills it, and the newest totals it
//! sent. Taking them is a non-blocking look at a channel, so no frame waits for a transcript.
//!
//! Must not know: how transcripts are read, how the totals are drawn.

use super::App;
use crate::tokens::worker::{Feed, Snapshot};

impl App {
    /// This app taking the token history from `feed`.
    #[must_use]
    pub fn with_tokens(mut self, feed: Feed) -> App {
        self.token_feed = Some(feed);
        self
    }

    /// The newest totals the worker has sent; `None` before the first, and for an app with no
    /// worker.
    pub fn tokens(&self) -> Option<&Snapshot> {
        self.tokens.as_ref()
    }

    /// Takes the newest snapshot that has arrived.
    pub(crate) fn poll_tokens(&mut self) {
        let latest = self.token_feed.as_ref().and_then(Feed::latest);
        if latest.is_some() {
            self.tokens = latest;
        }
    }

    /// Stops the worker and waits for the pass it is in to end, so that nothing of it is left
    /// running.
    pub fn finish_tokens(&mut self) {
        if let Some(feed) = &mut self.token_feed {
            feed.finish();
        }
    }
}
