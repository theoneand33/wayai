use serde::Deserialize;

use crate::Operation;

/// One line from the program.
#[derive(Debug, Deserialize)]
pub struct Request {
    /// Comes back with the answer.
    pub id: u64,
    #[serde(flatten)]
    pub operation: Operation,
}
