//! One vertical displacement per Wayland pointer frame. The role and
//! document can both be replaced between Axis and Frame, even on one output.

use super::State;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    owner: u64,
    role: u64,
    document: u64,
}

pub(super) struct AxisFrame {
    target: Target,
    delta: f64,
}

impl State {
    fn scroll_target(&self) -> Option<(usize, Target)> {
        let owner = self.pointer_focus?;
        let index = self.surface_index_by_owner(owner)?;
        let surface = &self.surfaces[index];
        (surface.mapped
            && surface.desired_mapped
            && !surface.awaiting_replacement_commit
            && !surface.presentation_failed)
            .then_some((
                index,
                Target {
                    owner,
                    role: surface.role_generation,
                    document: surface.instance_generation,
                },
            ))
    }

    pub(super) fn vertical_axis(&mut self, value: f64, version: u32) {
        let Some((_, target)) = self.scroll_target() else {
            self.pending_scroll = None;
            return;
        };
        let delta = match self.pending_scroll.take() {
            Some(frame) if frame.target == target => frame.delta + value,
            _ => value,
        };
        if delta != 0.0 && delta.is_finite() {
            self.pending_scroll = Some(AxisFrame { target, delta });
            if version < 5 {
                // Older wl_pointer versions do not send Frame.
                self.finish_axis_frame();
            }
        }
    }

    pub(super) fn finish_axis_frame(&mut self) {
        let Some(frame) = self.pending_scroll.take() else {
            return;
        };
        let Some((index, target)) = self.scroll_target() else {
            return;
        };
        if frame.target != target {
            return;
        }
        let surface = &mut self.surfaces[index];
        let Some(runtime) = surface.runtime.as_mut() else {
            return;
        };
        match runtime.pointer_scroll_vertical(frame.delta) {
            Ok(true) => {
                #[cfg(feature = "gpu-renderer")]
                {
                    surface.diagnostic_pending_revision_initiator =
                        super::DiagnosticRevisionInitiator::PointerScroll;
                }
                surface.scheduler.mark_dirty();
            }
            Ok(false) => {}
            Err(error) => self.fail(format!("pointer scroll rejected: {error}")),
        }
    }
}
