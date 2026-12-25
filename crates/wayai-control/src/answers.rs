use std::io;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::Mutex;

/// Writes answers one at a time, whoever they come from.
pub struct Answers<W>(Arc<Mutex<W>>);

impl<W> Clone for Answers<W> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<W: AsyncWrite + Unpin> Answers<W> {
    pub fn new(output: W) -> Self {
        Self(Arc::new(Mutex::new(output)))
    }

    pub async fn say(&self, line: &Value) -> io::Result<()> {
        self.write(line, &[]).await
    }

    pub async fn result(&self, id: u64, result: Result<Value, String>) -> io::Result<()> {
        self.say(&match result {
            Ok(value) => json!({ "id": id, "ok": value }),
            Err(error) => json!({ "id": id, "error": error }),
        })
        .await
    }

    /// A line and the bytes it announces.
    pub async fn write(&self, line: &Value, bytes: &[u8]) -> io::Result<()> {
        let mut text = line.to_string();
        text.push('\n');
        let mut output = self.0.lock().await;
        output.write_all(text.as_bytes()).await?;
        output.write_all(bytes).await?;
        output.flush().await
    }
}
