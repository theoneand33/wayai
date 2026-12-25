//! One screen for one program: the program that started wayai sends requests as lines of JSON
//! and gets answers the same way, usually over wayai's stdin and stdout.
//!
//! It is for an agent that has its own way of looking and acting, where MCP is for models. It
//! moves the pointer and holds keys itself, and gets the screen's raw pixels as they change.
//!
//! Requests are `{"id": 1, "op": "move", "x": 10, "y": 20}`; see [`Operation`] for the others.
//! Every answer is `{"id": 1, "ok": ...}` or `{"id": 1, "error": "..."}`. Input is carried out
//! in the order it was sent. `desktop` and `frame` answer once there is something new, so other
//! answers can overtake them. The answer to `frame` is followed by `bytes` bytes of pixels.
//!
//! While a person drives in the viewer, input is refused, except for letting go of what is held.
//! When the requests end, so does [`serve`]: the screen does not outlive the program.

mod answers;
mod desktop;
mod frames;
mod operation;
mod request;
mod server;

pub use operation::{Input, Operation};
pub use server::serve;

/// Goes up whenever a program made for the one before would misunderstand this one.
pub const PROTOCOL: u32 = 1;
