//! Translate the compositor's XKB map, never physical US key positions.
//! No text, compose state, environment-selected keymap or repeat timer.

use super::Command;
use std::{fs::File, os::unix::fs::FileExt, ptr::NonNull};
use xkbcommon_dl::{self as xkb, keysyms as sym};

pub(super) struct Keymap {
    api: &'static xkb::XkbCommon,
    state: NonNull<xkb::xkb_state>,
}

impl Keymap {
    pub(super) fn read(file: File, size: u32) -> Option<Self> {
        // Wayland supplies a NUL-terminated XKB_V1 string in a shared file.
        // Bound the copy and avoid sharing mutable mappings with the server.
        if !(2..=4 * 1024 * 1024).contains(&size) {
            return None;
        }
        let mut bytes = vec![0; size as usize];
        file.read_exact_at(&mut bytes, 0).ok()?;
        let text = std::ffi::CStr::from_bytes_with_nul(&bytes).ok()?;
        Self::parse(text)
    }

    fn parse(text: &std::ffi::CStr) -> Option<Self> {
        let api = xkb::xkbcommon_option()?;
        // SAFETY: the library is process-static. The compositor supplies a
        // complete map; disable include paths. The input lives through parsing.
        // A state holds its own reference to the map. Release each temporary
        // before propagating null; Drop releases the sole owned state.
        unsafe {
            let context = NonNull::new((api.xkb_context_new)(
                xkb::xkb_context_flags::XKB_CONTEXT_NO_DEFAULT_INCLUDES,
            ))?;
            (api.xkb_context_set_log_level)(
                context.as_ptr(),
                xkb::xkb_log_level::XKB_LOG_LEVEL_CRITICAL,
            );
            let map = (api.xkb_keymap_new_from_string)(
                context.as_ptr(),
                text.as_ptr(),
                xkb::xkb_keymap_format::XKB_KEYMAP_FORMAT_TEXT_V1,
                xkb::xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS,
            );
            (api.xkb_context_unref)(context.as_ptr());
            let map = NonNull::new(map)?;
            let state = (api.xkb_state_new)(map.as_ptr());
            (api.xkb_keymap_unref)(map.as_ptr());
            Some(Self {
                api,
                state: NonNull::new(state)?,
            })
        }
    }

    pub(super) fn modifiers(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        // SAFETY: the event loop exclusively owns this live state. Wayland,
        // not individual Key events, supplies the authoritative modifier mask.
        unsafe {
            (self.api.xkb_state_update_mask)(
                self.state.as_ptr(),
                depressed,
                latched,
                locked,
                0,
                0,
                group,
            );
        }
    }

    pub(super) fn command(&self, key: u32) -> Option<Command> {
        let code = key.checked_add(8)?;
        // SAFETY: all names are static NUL-terminated strings. No state
        // reference escapes this call.
        let active = |name: &std::ffi::CStr| unsafe {
            (self.api.xkb_state_mod_name_is_active)(
                self.state.as_ptr(),
                name.as_ptr(),
                xkb::xkb_state_component::XKB_STATE_MODS_EFFECTIVE,
            ) > 0
        };
        if [c"Control", c"Mod1", c"Mod3", c"Mod4", c"Mod5"]
            .into_iter()
            .any(active)
        {
            return None;
        }
        let shift = active(c"Shift");
        // SAFETY: the state is live; unassigned codes give NoSymbol.
        let symbol = unsafe { (self.api.xkb_state_key_get_one_sym)(self.state.as_ptr(), code) };
        match symbol {
            sym::Tab | sym::KP_Tab => Some(Command::Traverse { reverse: shift }),
            sym::ISO_Left_Tab => Some(Command::Traverse { reverse: true }),
            sym::Return | sym::KP_Enter | sym::space if !shift => Some(Command::Activate),
            sym::Escape if !shift => Some(Command::Close),
            _ => None,
        }
    }
}

impl Drop for Keymap {
    fn drop(&mut self) {
        // SAFETY: this is the unique owner of the handle created above.
        unsafe { (self.api.xkb_state_unref)(self.state.as_ptr()) };
    }
}
