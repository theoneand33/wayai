use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;
use wayai_core::{Command, CommandError, CommandSink, Screenshot, request};

/// How often to ask whether anything has changed.
const INTERVAL: Duration = Duration::from_millis(8);
/// The least time between two pictures.
const PACE: Duration = Duration::from_millis(20);

/// The screen's pictures, each once.
pub struct Frames {
    sink: Arc<dyn CommandSink>,
    /// The last picture, the count of changes before it, and when it was asked for.
    last: Option<(Screenshot, u64, Instant)>,
}

impl Frames {
    pub fn new(sink: Arc<dyn CommandSink>) -> Self {
        Self { sink, last: None }
    }

    /// The next picture that differs from the last, without the pointer, and when it was asked
    /// for: it shows the screen as it was then, or a little later.
    pub async fn next(&mut self) -> Result<(&Screenshot, Instant), CommandError> {
        loop {
            if let Some((_, _, at)) = &self.last {
                tokio::time::sleep_until(*at + PACE).await;
            }
            let changes = self.changed().await?;
            let at = Instant::now();
            let picture = request(self.sink.as_ref(), Command::CleanScreenshot).await?;
            let is_new = self.last.as_ref().is_none_or(|(last, ..)| *last != picture);
            self.last = Some((picture, changes, at));
            if is_new {
                break;
            }
        }
        let (picture, _, at) = self.last.as_ref().expect("the loop ends with a picture");
        Ok((picture, *at))
    }

    /// Waits for a change after the last picture. Returns the count of changes.
    async fn changed(&self) -> Result<u64, CommandError> {
        loop {
            let changes = request(self.sink.as_ref(), Command::ScreenChanges).await?;
            if self
                .last
                .as_ref()
                .is_none_or(|(_, seen, _)| *seen != changes)
            {
                return Ok(changes);
            }
            tokio::time::sleep(INTERVAL).await;
        }
    }
}
