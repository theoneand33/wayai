//! Keymaps generated on the fly for typing characters the US layout lacks: the layout itself,
//! with each missing keysym on one of the keys F13 to F24, reachable without modifiers.
//!
//! Those keys, because Chromium ignores a keycode it knows no key for, such as most of those
//! the layout leaves without symbols, and because no app does something else on them.

use std::fmt::Write;

use smithay::input::keyboard::{Keycode, Keysym, xkb};

/// The xkb keycodes of F13 to F24.
const FIRST_KEY: u32 = 191;
/// How many keysyms fit on one generated keymap.
pub const CAPACITY: usize = 12;

/// The key that has the keysym at `index`.
pub fn keycode(index: usize) -> Keycode {
    let offset = u32::try_from(index).expect("indexes are below CAPACITY");
    Keycode::new(FIRST_KEY + offset)
}

/// The US layout as an xkb keymap (text v1 format), with `keysyms[i]` on [`keycode`]`(i)`.
/// Takes at most [`CAPACITY`] keysyms.
pub fn keymap_text(keysyms: &[Keysym]) -> String {
    let mut symbols = String::new();
    for (index, &keysym) in keysyms.iter().enumerate() {
        let name = xkb::keysym_get_name(keysym);
        let _ = writeln!(
            symbols,
            "    replace key <FK{}> {{ type = \"ONE_LEVEL\", symbols[1] = [ {name} ] }};",
            13 + index
        );
    }
    format!(
        "xkb_keymap {{\n\
         xkb_keycodes \"wayai\" {{ include \"evdev+aliases(qwerty)\" }};\n\
         xkb_types \"wayai\" {{ include \"complete\" }};\n\
         xkb_compatibility \"wayai\" {{ include \"complete\" }};\n\
         xkb_symbols \"wayai\" {{\n    include \"pc+us+inet(evdev)\"\n{symbols}}};\n\
         }};\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_and_maps_each_keysym_to_its_key() {
        let keysyms = [
            xkb::utf32_to_keysym('é'.into()),
            xkb::utf32_to_keysym('😀'.into()),
        ];
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_string(
            &context,
            keymap_text(&keysyms),
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .expect("generated keymap compiles");
        for (index, keysym) in keysyms.iter().enumerate() {
            assert_eq!(
                keymap.key_get_syms_by_level(keycode(index), 0, 0),
                [*keysym]
            );
        }
        let a = Keycode::new(38);
        assert_eq!(
            keymap.key_get_syms_by_level(a, 0, 0),
            [Keysym::a],
            "the layout stays"
        );
    }
}
