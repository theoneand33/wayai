use crate::{MouseButton, PhysicalKey, ScreenPoint};

/// One device event from an agent that plans its own movements and timing, unlike the whole
/// gestures of [`crate::InputAction`]. It is injected as it arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceInput {
    /// The pointer is now at this output pixel.
    Move {
        to: ScreenPoint,
    },
    Button {
        button: MouseButton,
        pressed: bool,
    },
    /// Turns the wheel at the pointer, in 120ths of a step. Positive `dy` scrolls down,
    /// positive `dx` right.
    Scroll {
        dx: i32,
        dy: i32,
    },
    Key {
        key: PhysicalKey,
        pressed: bool,
    },
}
