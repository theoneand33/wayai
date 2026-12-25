//! Device events from an agent that plans its own movements and timing.

use wayai_core::{CommandError, DeviceInput};

use super::{keyboard, pointer};
use crate::state::State;

pub fn apply(state: &mut State, input: DeviceInput) -> Result<(), CommandError> {
    match input {
        DeviceInput::Move { to } => pointer::jump(state, to),
        DeviceInput::Button { button, pressed } => {
            pointer::button(state, button, pressed);
            Ok(())
        }
        DeviceInput::Scroll { dx, dy } => {
            pointer::scroll(state, dx, dy);
            Ok(())
        }
        DeviceInput::Key { key, pressed } => keyboard::physical(state, key, pressed),
    }
}
