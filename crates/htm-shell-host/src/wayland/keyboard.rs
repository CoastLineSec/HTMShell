//! Non-exclusive keyboard navigation for opted-in manifest overlays.
//! The seat owns the keymap and held keys. Each document owns its own focus.
mod keymap;

use super::*;
use crate::manifest::OverlayKeyboard;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use zwlr_layer_surface_v1::KeyboardInteractivity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Traverse { reverse: bool },
    Activate,
    Close,
}

struct Focus {
    owner: u64,
    surface: wl_surface::WlSurface,
}

#[derive(Default)]
pub(super) struct Keyboard {
    pub(super) proxy: Option<WlKeyboard>,
    focus: Option<Focus>,
    map: Option<keymap::Keymap>,
    modifiers: Option<[u32; 4]>,
    // Linux input key codes through KEY_MAX. Ignore out-of-range events.
    held: [u64; 12],
}

impl Keyboard {
    fn record_key(&mut self, key: u32, pressed: bool) -> bool {
        let Some(word) = self.held.get_mut((key / 64) as usize) else {
            return false;
        };
        let bit = 1 << (key % 64);
        let fresh = *word & bit == 0;
        if pressed {
            *word |= bit;
        } else {
            *word &= !bit;
        }
        pressed && fresh
    }

    fn sync_modifiers(&mut self) {
        if let (Some(map), Some([depressed, latched, locked, group])) =
            (&mut self.map, self.modifiers)
        {
            map.modifiers(depressed, latched, locked, group);
        }
    }
}

impl State {
    fn keyboard_requested(&self) -> bool {
        matches!(&self.options, SessionOptions::Manifest(options)
            if options.manifest.manifest().surfaces.iter().any(|surface|
                surface.overlay().is_some_and(|o| o.keyboard_interactivity == OverlayKeyboard::OnDemand)))
    }

    pub(super) fn keyboard_mode(&self, kind: SurfaceKind, version: u32) -> KeyboardInteractivity {
        if kind == SurfaceKind::Overlay
            && version >= 4
            && self.keyboard_requested()
            && xkbcommon_dl::xkbcommon_option().is_some()
        {
            KeyboardInteractivity::OnDemand
        } else {
            KeyboardInteractivity::None
        }
    }

    pub(super) fn keyboard_capability(
        &mut self,
        seat: &wl_seat::WlSeat,
        available: bool,
        qh: &QueueHandle<Self>,
    ) {
        if !available {
            self.release_keyboard();
        } else if self.keyboard.proxy.is_none()
            && self.keyboard_requested()
            && xkbcommon_dl::xkbcommon_option().is_some()
        {
            self.keyboard.proxy = Some(seat.get_keyboard(qh, ()));
        }
    }

    pub(super) fn release_keyboard(&mut self) {
        self.clear_keyboard_focus();
        if let Some(keyboard) = self.keyboard.proxy.take()
            && keyboard.version() >= 3
        {
            keyboard.release();
        }
        self.keyboard.map = None;
    }

    pub(super) fn keyboard_unmap(&mut self, owner: u64) {
        if self
            .keyboard
            .focus
            .as_ref()
            .is_some_and(|f| f.owner == owner)
        {
            self.clear_keyboard_focus();
        }
    }

    fn clear_keyboard_focus(&mut self) {
        self.keyboard.held.fill(0);
        self.keyboard.modifiers = None;
        if let Some(focus) = self.keyboard.focus.take()
            && let Some(index) = self.surface_index_by_owner(focus.owner)
        {
            let surface = &mut self.surfaces[index];
            if surface
                .runtime
                .as_mut()
                .is_some_and(LiveDocument::keyboard_blur)
                && surface.mapped
                && surface.desired_mapped
            {
                surface.scheduler.mark_dirty();
            }
        }
    }

    fn keyboard_enter(&mut self, surface: wl_surface::WlSurface, keys: &[u8]) {
        // Never keep delivering to the previous surface if an incoming
        // Enter no longer corresponds to a mapped role.
        self.clear_keyboard_focus();
        let Some(target) = self.surfaces.iter().find(|s| {
            s.kind == SurfaceKind::Overlay
                && s.mapped
                && s.desired_mapped
                && s.surface.as_ref() == Some(&surface)
                && s.layer_surface.as_ref().is_some_and(|role| {
                    self.keyboard_mode(s.kind, role.version()) == KeyboardInteractivity::OnDemand
                })
        }) else {
            return;
        };
        let owner = target.owner;
        self.keyboard.focus = Some(Focus { owner, surface });
        // Keys depressed before Enter never initiate actions in this window.
        for &bytes in keys.as_chunks::<4>().0 {
            self.keyboard.record_key(u32::from_ne_bytes(bytes), true);
        }
    }

    fn keyboard_command(&mut self, command: Command) {
        let Some(focus) = &self.keyboard.focus else {
            return;
        };
        let owner = focus.owner;
        let Some(index) = self.surface_index_by_owner(owner) else {
            return;
        };
        let surface = &mut self.surfaces[index];
        // Reopening allocates a different wl_surface. A document replacement
        // retains the seat focus but starts with no selected control.
        if surface.surface.as_ref() != Some(&focus.surface)
            || !surface.mapped
            || !surface.desired_mapped
            || surface.awaiting_replacement_commit
            || surface.presentation_failed
        {
            return;
        }
        let Some(runtime) = &mut surface.runtime else {
            return;
        };
        let result = match command {
            Command::Traverse { reverse } => runtime.keyboard_traverse(reverse),
            Command::Activate => runtime.keyboard_activate(),
            Command::Close => Ok(false),
        };
        match result {
            Ok(true) => {
                // Focus CSS can remove the only dismissal route. Do not wait
                // for a frame callback (or a later key) to retire this card.
                if runtime.validate_standalone_input().is_err() {
                    self.dismiss_unsafe_cards(vec![owner]);
                    return;
                }
                #[cfg(feature = "gpu-renderer")]
                {
                    surface.diagnostic_pending_revision_initiator =
                        DiagnosticRevisionInitiator::Keyboard;
                }
                surface.scheduler.mark_dirty();
            }
            Ok(false) => {}
            Err(error) => return self.fail(format!("keyboard navigation rejected: {error}")),
        }
        let action = match command {
            Command::Close => Some(LiveAction::CloseOverlay),
            Command::Activate => runtime.take_routed_action(),
            Command::Traverse { .. } => None,
        };
        if let Some(action) = action {
            self.dispatch_action(index, action, None);
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        keyboard: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if state.keyboard.proxy.as_ref() != Some(keyboard) {
            return;
        }
        match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                state.keyboard.map = match format {
                    WEnum::Value(wl_keyboard::KeymapFormat::XkbV1) => {
                        keymap::Keymap::read(fd.into(), size)
                    }
                    _ => None,
                };
                state.keyboard.sync_modifiers();
            }
            wl_keyboard::Event::Enter { surface, keys, .. } => state.keyboard_enter(surface, &keys),
            wl_keyboard::Event::Leave { surface, .. }
                if state
                    .keyboard
                    .focus
                    .as_ref()
                    .is_some_and(|f| f.surface == surface) =>
            {
                state.clear_keyboard_focus();
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                state.keyboard.modifiers = Some([mods_depressed, mods_latched, mods_locked, group]);
                state.keyboard.sync_modifiers();
            }
            wl_keyboard::Event::Key {
                key,
                state: key_state,
                ..
            } if state.keyboard.focus.is_some() => {
                let pressed = match key_state {
                    WEnum::Value(wl_keyboard::KeyState::Pressed) => true,
                    WEnum::Value(wl_keyboard::KeyState::Released) => false,
                    _ => return,
                };
                if state.keyboard.record_key(key, pressed)
                    && state.keyboard.modifiers.is_some()
                    && let Some(command) =
                        state.keyboard.map.as_ref().and_then(|map| map.command(key))
                {
                    state.keyboard_command(command);
                }
            }
            // No repeat timer or text input.
            _ => {}
        }
    }
}
