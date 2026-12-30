//! Pointer capture, hit selection and range reconciliation on the owning live document.
//! The host consumes the resulting intent; no input handler talks to a provider.

use blitz_dom::{Document, LocalName};
use blitz_traits::events::{
    BlitzPointerEvent, BlitzPointerId, MouseEventButton, MouseEventButtons, Point, PointerCoords,
    PointerDetails, UiEvent,
};

use super::{
    LiveAction, LiveDocument, MarkupProfile, PendingActivation, PendingRange,
    PipeWireAudioOperation, PipeWireAudioTarget, PipeWireControlIdentity, PipeWireControlLocator,
    PipeWireControlRequest, PipeWireControlState, PipeWireDefaultControlRequest,
    PipeWireDefaultRole, PipeWireDefaultTarget, PipeWireDesiredVolume, PipeWirePeakActionRequest,
    PipeWirePeakOperation, pipewire_audio_target, pipewire_mute_operation, required_selector,
};
use crate::builtin::{BuiltInElementKind, STATE_ATTRIBUTE, ShellAction};
use crate::{ExperimentalNodeIdentity, NumericValue, RepeatSource, RuntimeError, StateValueFormat};

mod scroll;
mod scroll_style;

impl LiveDocument {
    /// The last surface-local point, without capture, target or activation state.
    pub fn pointer_position(&self) -> Option<(f64, f64)> {
        self.last_pointer.map(|p| (f64::from(p.x), f64::from(p.y)))
    }

    pub fn pointer_move(&mut self, x: f64, y: f64) -> Result<bool, RuntimeError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(RuntimeError::InvalidMutationTarget(
                "pointer coordinates must be finite".into(),
            ));
        }
        // The native input mask is empty for this profile. Do not retain a
        // pointer or apply hover when a host replays a position on reload.
        if self.panel_input_suspended()
            || (self.markup == MarkupProfile::Standalone
                && self.builtins.action_candidates().next().is_none())
        {
            return Ok(false);
        }
        if x < 0.0 || y < 0.0 {
            return Ok(self.pointer_leave());
        }
        let point = checked_point(x, y)?;
        self.last_pointer = Some(point);
        if self.pressed_range.is_some() {
            return self.update_pressed_range(point);
        }
        let changed = self.refresh_hover(point);
        if changed {
            self.resolve();
        }
        Ok(changed)
    }

    pub fn pointer_leave(&mut self) -> bool {
        let mut changed = self.document.clear_hover();
        changed |= self.clear_scroll_hover();
        if let Some(node) = self.pressed_range.as_ref().map(|range| range.node) {
            changed |= self.cancel_range_capture(node).unwrap_or(false);
        }
        if self.pressed_action.take().is_some() {
            changed |= self.cancel_pointer_press();
        }
        self.last_pointer = None;
        if changed {
            self.resolve();
        }
        changed
    }

    // Unmap can retain the document without receiving a release. Drop both
    // raw Blitz slots directly: PointerUp would re-hit and generate a click.
    fn cancel_pointer_press(&mut self) -> bool {
        self.document.set_mousedown_node_id(None);
        self.clear_scroll_active() || self.document.unactive_node()
    }

    // Losing eligibility cancels a held gesture even if layout restores
    // the button before release. Moving off a still-visible button alone
    // is not a cancellation; release must still hit the same live action.
    pub(super) fn reconcile_button_press(&mut self) -> bool {
        let Some(PendingActivation { node, action }) = &self.pressed_action else {
            return false;
        };
        let eligible = match action {
            LiveAction::StandaloneOverlay { control, target } => {
                self.authorizes_overlay_control(control, target.as_deref())
            }
            LiveAction::StandaloneMute { request, guard } => {
                self.authorizes_standalone_mute(request, *guard)
            }
            LiveAction::StandaloneProfile {
                action,
                control,
                guard,
            } => self.authorizes_standalone_profile(*action, control, *guard),
            // Registered and legacy buttons have no standalone route. Check
            // the original node generation before consulting its layout.
            _ => {
                self.markup == MarkupProfile::RequiredControls
                    && matches!(self.node_is_disabled(*node), Ok(false))
            }
        };
        if eligible && self.pointer_button_box(node.slot).is_some() {
            return false;
        }
        self.pressed_action = None;
        self.cancel_pointer_press()
    }

    fn begin_pointer_press(&mut self, point: Point<f32>) {
        if self.scrolled_nodes.is_empty() && self.scroll_hover.is_none() {
            self.document.handle_ui_event(UiEvent::untimed(
                blitz_traits::events::UiEventData::PointerDown(pointer_event(
                    point.x, point.y, true,
                )),
            ));
            // Only keyboard traversal owns focus in an opted-in overlay.
            // Newer Blitz also focuses buttons on pointer down.
            self.document.clear_focus();
        } else {
            self.press_scroll_target(point);
        }
    }

    fn release_pointer_press(&mut self, point: Point<f32>) {
        if self.clear_scroll_active() {
            self.refresh_hover(point);
            return;
        }
        self.document.handle_ui_event(UiEvent::untimed(
            blitz_traits::events::UiEventData::PointerUp(pointer_event(point.x, point.y, false)),
        ));
        self.document.set_mousedown_node_id(None);
    }

    pub fn pointer_primary(&mut self, pressed: bool) -> Result<bool, RuntimeError> {
        let Some(point) = self.last_pointer else {
            return Ok(false);
        };
        match pressed {
            true if self.pressed_action.is_none() && self.pressed_range.is_none() => {
                if let Some(range) = self.range_at(point.x, point.y)? {
                    self.clear_keyboard_focus();
                    self.begin_pointer_press(point);
                    self.pressed_range = Some(range);
                    self.update_pressed_range(point)?;
                    self.resolve();
                    return Ok(true);
                }
                let Some(action) = self.action_at(point.x, point.y)? else {
                    return Ok(false);
                };
                self.clear_keyboard_focus();
                self.begin_pointer_press(point);
                self.pressed_action = Some(action);
                self.resolve();
                Ok(true)
            }
            false if self.pressed_action.is_some() => {
                let pressed_action = self.pressed_action.take().expect("checked above");
                self.release_pointer_press(point);
                let released_action = self.action_at(point.x, point.y)?;
                if released_action.as_ref() == Some(&pressed_action) {
                    self.click_count = self.click_count.saturating_add(1);
                    let action = pressed_action.action;
                    if action == LiveAction::SingleOverlayActivate {
                        self.apply_click_mutation()?;
                    }
                    self.pending_action = Some(action);
                }
                self.resolve();
                Ok(true)
            }
            false if self.pressed_range.is_some() => {
                self.update_pressed_range(point)?;
                self.release_pointer_press(point);
                self.pressed_range = None;
                self.resolve();
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn action_at(&self, x: f32, y: f32) -> Result<Option<PendingActivation>, RuntimeError> {
        let inside = |bounds: &super::LogicalRect| {
            x >= bounds.x
                && x < bounds.x + bounds.width
                && y >= bounds.y
                && y < bounds.y + bounds.height
        };
        // An implicit pointer grab may deliver the release outside the
        // native region, even over a button overflowing the card.
        if let Some(card) = self.standalone_card()?
            && !inside(&card)
        {
            return Ok(None);
        }
        let hit_path = crate::hit::control_hit_path(&self.document, x, y);
        self.find_enabled_action(|node| {
            self.control_is_hit(node.slot, &hit_path)
                && (self.markup != MarkupProfile::Standalone
                    || self
                        .pointer_button_box(node.slot)
                        .as_ref()
                        .is_some_and(inside))
        })
    }

    // Both input paths use the same live guards and typed action targets.
    // Only construct an intent when the caller selects a candidate.
    pub(super) fn find_enabled_action(
        &self,
        mut select: impl FnMut(ExperimentalNodeIdentity) -> bool,
    ) -> Result<Option<PendingActivation>, RuntimeError> {
        if !self.uses_legacy_controls() {
            for monitor in self.peak_monitors.values().chain(
                self.repeats
                    .values()
                    .flat_map(|repeat| repeat.items.values())
                    .flat_map(|item| item.peak_monitors.values()),
            ) {
                for element in monitor.elements.iter().rev() {
                    let Some(action) = element.declaration.action else {
                        continue;
                    };
                    if self.node_is_disabled(element.node)? {
                        continue;
                    }
                    let Some(operation) = PipeWirePeakOperation::from_action(action) else {
                        continue;
                    };
                    if !select(element.node) {
                        continue;
                    }
                    let control = PipeWireControlIdentity {
                        document_generation: self.document_identity,
                        locator: PipeWireControlLocator::Peak {
                            monitor: monitor.identity.locator.clone(),
                            local_id: element.declaration.local_id.clone(),
                        },
                    };
                    return Ok(Some(PendingActivation {
                        node: element.node,
                        action: LiveAction::PipeWirePeak(PipeWirePeakActionRequest {
                            control,
                            monitor: monitor.identity.clone(),
                            operation,
                        }),
                    }));
                }
            }
            for (repeat_id, repeat) in &self.repeats {
                if repeat.declaration.source != RepeatSource::PipeWireNodes {
                    continue;
                }
                for item_key in repeat.order.iter().rev() {
                    let item = &repeat.items[item_key];
                    for element in item.elements.iter().rev() {
                        let Some(action) = element.declaration.action else {
                            continue;
                        };
                        if element.declaration.kind != BuiltInElementKind::ActionButton
                            || self.node_is_disabled(element.node)?
                        {
                            continue;
                        }
                        if select(element.node) {
                            let control = PipeWireControlIdentity {
                                document_generation: self.document_identity,
                                locator: PipeWireControlLocator::Repeated {
                                    repeat_id: repeat_id.clone(),
                                    item_key: item_key.clone(),
                                    local_id: element.declaration.local_id.clone(),
                                },
                            };
                            let emitted = match action {
                                ShellAction::PipeWireDefaultsSetPreferredSink => {
                                    LiveAction::PipeWireDefault(PipeWireDefaultControlRequest {
                                        control,
                                        role: PipeWireDefaultRole::Sink,
                                        target: PipeWireDefaultTarget::NodeItem {
                                            source_generation: repeat.source_generation,
                                            item_key: item_key.clone(),
                                        },
                                    })
                                }
                                ShellAction::PipeWireDefaultsSetPreferredSource => {
                                    LiveAction::PipeWireDefault(PipeWireDefaultControlRequest {
                                        control,
                                        role: PipeWireDefaultRole::Source,
                                        target: PipeWireDefaultTarget::NodeItem {
                                            source_generation: repeat.source_generation,
                                            item_key: item_key.clone(),
                                        },
                                    })
                                }
                                _ => LiveAction::PipeWireAudio(PipeWireControlRequest {
                                    control,
                                    target: PipeWireAudioTarget::NodeItem {
                                        source_generation: repeat.source_generation,
                                        item_key: item_key.clone(),
                                    },
                                    operation: pipewire_mute_operation(action)?,
                                    volume: None,
                                }),
                            };
                            return Ok(Some(PendingActivation {
                                node: element.node,
                                action: emitted,
                            }));
                        }
                    }
                }
            }
            for html_id in self.builtins.action_candidates() {
                let Some(target) =
                    self.builtins
                        .action_target(html_id, &self.document, &self.identities)?
                else {
                    continue;
                };
                if select(target.node) {
                    if self.markup == MarkupProfile::Standalone {
                        if target.action.standalone_profile().is_some() {
                            let Some(guard) = self.profile_guard(target.action) else {
                                continue;
                            };
                            return Ok(Some(PendingActivation {
                                node: target.node,
                                action: LiveAction::StandaloneProfile {
                                    action: target.action,
                                    control: PipeWireControlIdentity {
                                        document_generation: self.document_identity,
                                        locator: PipeWireControlLocator::Element(target.id.html_id),
                                    },
                                    guard,
                                },
                            }));
                        }
                        if target.pipewire_target.is_some() {
                            let control = PipeWireControlIdentity {
                                document_generation: self.document_identity,
                                locator: PipeWireControlLocator::Element(target.id.html_id.clone()),
                            };
                            let request = super::pipewire_mute_request(
                                target.action,
                                target.pipewire_target,
                                control,
                            )?;
                            let Some(guard) = self.mute_guard(&request.target) else {
                                continue;
                            };
                            return Ok(Some(PendingActivation {
                                node: target.node,
                                action: LiveAction::StandaloneMute { request, guard },
                            }));
                        }
                        match (&target.action, &target.overlay_target) {
                            (ShellAction::OverlayToggle, Some(_))
                            | (ShellAction::OverlayClose, None) => {}
                            _ => {
                                return Err(RuntimeError::InvalidMutationTarget(
                                    "standalone button has no matching overlay authorization"
                                        .into(),
                                ));
                            }
                        }
                        return Ok(Some(PendingActivation {
                            node: target.node,
                            action: LiveAction::StandaloneOverlay {
                                control: target.id,
                                target: target.overlay_target,
                            },
                        }));
                    }
                    let control = PipeWireControlIdentity {
                        document_generation: self.document_identity,
                        locator: PipeWireControlLocator::Element(target.id.html_id.clone()),
                    };
                    return Ok(Some(PendingActivation {
                        node: target.node,
                        action: LiveAction::from_registered(
                            target.action,
                            target.target,
                            target.pipewire_target,
                            control,
                        )?,
                    }));
                }
            }
            return Ok(None);
        }
        for (selector, action) in self.kind.actions() {
            let slot = required_selector(&self.document, selector)?;
            let node = self.identities.identity_for_slot(&self.document, slot)?;
            if !self.node_is_disabled(node)? && select(node) {
                return Ok(Some(PendingActivation {
                    node,
                    action: action.clone(),
                }));
            }
        }
        Ok(None)
    }

    pub(super) fn range_at(&self, x: f32, y: f32) -> Result<Option<PendingRange>, RuntimeError> {
        let hit_path = crate::hit::control_hit_path(&self.document, x, y);
        for (repeat_id, repeat) in &self.repeats {
            if repeat.declaration.source != RepeatSource::PipeWireNodes {
                continue;
            }
            for item_key in repeat.order.iter().rev() {
                let item = &repeat.items[item_key];
                for (contextual_id, contextual) in &item.contextual_repeats {
                    for channel_item_key in contextual.order.iter().rev() {
                        let channel = &contextual.items[channel_item_key];
                        for element in channel.elements.iter().rev() {
                            let Some(range) = element.declaration.range else {
                                continue;
                            };
                            if self.node_is_disabled(element.node)? {
                                continue;
                            }
                            if self.control_is_hit(element.node.slot, &hit_path) {
                                return Ok(Some(PendingRange {
                                    control: PipeWireControlIdentity {
                                        document_generation: self.document_identity,
                                        locator: PipeWireControlLocator::Contextual {
                                            repeat_id: repeat_id.clone(),
                                            node_item_key: item_key.clone(),
                                            contextual_id: contextual_id.clone(),
                                            channel_item_key: channel_item_key.clone(),
                                            local_id: element.declaration.local_id.clone(),
                                        },
                                    },
                                    target: PipeWireAudioTarget::ChannelItem {
                                        source_generation: repeat.source_generation,
                                        node_item_key: item_key.clone(),
                                        layout_generation: contextual.source_generation,
                                        channel_item_key: channel_item_key.clone(),
                                    },
                                    operation: PipeWireAudioOperation::SetChannelVolume,
                                    node: element.node,
                                    range,
                                    authoritative_value: self
                                        .node_attribute(element.node, "value")?,
                                    last_desired: None,
                                }));
                            }
                        }
                    }
                }
                for element in item.elements.iter().rev() {
                    let Some(range) = element.declaration.range else {
                        continue;
                    };
                    if self.node_is_disabled(element.node)? {
                        continue;
                    }
                    if self.control_is_hit(element.node.slot, &hit_path) {
                        return Ok(Some(PendingRange {
                            control: PipeWireControlIdentity {
                                document_generation: self.document_identity,
                                locator: PipeWireControlLocator::Repeated {
                                    repeat_id: repeat_id.clone(),
                                    item_key: item_key.clone(),
                                    local_id: element.declaration.local_id.clone(),
                                },
                            },
                            target: PipeWireAudioTarget::NodeItem {
                                source_generation: repeat.source_generation,
                                item_key: item_key.clone(),
                            },
                            operation: PipeWireAudioOperation::SetVolume,
                            node: element.node,
                            range,
                            authoritative_value: self.node_attribute(element.node, "value")?,
                            last_desired: None,
                        }));
                    }
                }
            }
        }
        for declaration in self.builtins.declarations() {
            let Some(range) = declaration.range else {
                continue;
            };
            let node = self
                .builtins
                .indexed_node(&declaration.id.html_id)
                .ok_or_else(|| {
                    RuntimeError::InvalidMutationTarget(format!(
                        "range control `#{}` disappeared",
                        declaration.id.html_id
                    ))
                })?;
            if self.node_is_disabled(node)? {
                continue;
            }
            if self.control_is_hit(node.slot, &hit_path) {
                return Ok(Some(PendingRange {
                    control: PipeWireControlIdentity {
                        document_generation: self.document_identity,
                        locator: PipeWireControlLocator::Element(declaration.id.html_id.clone()),
                    },
                    target: pipewire_audio_target(range.target)?,
                    operation: PipeWireAudioOperation::SetVolume,
                    node,
                    range,
                    authoritative_value: self.node_attribute(node, "value")?,
                    last_desired: None,
                }));
            }
        }
        Ok(None)
    }

    fn node_is_disabled(&self, identity: ExperimentalNodeIdentity) -> Result<bool, RuntimeError> {
        Ok(self.node_attribute(identity, "disabled")?.is_some())
    }

    pub(super) fn control_is_hit(
        &self,
        slot: blitz_dom::NodeId,
        hit_path: &[blitz_dom::NodeId],
    ) -> bool {
        let nearest_control = hit_path.iter().find(|candidate| {
            self.document.get_node(**candidate).is_some_and(|node| {
                node.element_data().is_some_and(|element| {
                    matches!(
                        element.attr(LocalName::from("data-htm-element")),
                        Some("action-button" | "range-control")
                    )
                })
            })
        });
        nearest_control.map_or_else(|| hit_path.contains(&slot), |hit| *hit == slot)
            && self
                .document
                .get_node(slot)
                .is_some_and(crate::hit::control_accepts_pointer)
            // Registered controls do not go through the standalone pointer
            // box gate. Do not dispatch through a wholly elided inline box.
            && (self.markup == MarkupProfile::Standalone
                || !crate::hit::paint_path(&self.document, slot)
                    .is_some_and(|path| crate::hit::suppressed_by_marker(&self.document, &path)))
    }

    fn update_pressed_range(&mut self, point: Point<f32>) -> Result<bool, RuntimeError> {
        let Some(mut pending) = self.pressed_range.take() else {
            return Ok(false);
        };
        let bounds = self.bounds_for_identity(pending.node)?;
        let Some(local_x) =
            crate::hit::captured_control_x(&self.document, pending.node.slot, point.x, point.y)
        else {
            // A style change can make the transform singular mid-drag.
            // Preserve capture for pointer-up, but issue no volume request.
            self.pressed_range = Some(pending);
            return Ok(false);
        };
        let span = f64::from(bounds.width.max(1.0));
        let position = (f64::from(local_x) / span).clamp(0.0, 1.0);
        let minimum = pending.range.minimum.get();
        let maximum = pending.range.maximum.get();
        let step = pending.range.step.get();
        let raw = minimum + position * (maximum - minimum);
        let steps = ((raw - minimum) / step).round();
        let desired = (minimum + steps * step).clamp(minimum, maximum);
        let desired = PipeWireDesiredVolume::new(desired).ok_or_else(|| {
            RuntimeError::InvalidMutationTarget("range produced an invalid volume".into())
        })?;
        let changed = pending.last_desired != Some(desired);
        if changed {
            let value = NumericValue::Decimal(desired.get())
                .format(StateValueFormat::Raw)
                .map_err(|error| {
                    RuntimeError::InvalidMutationTarget(format!(
                        "range value could not be formatted: {error}"
                    ))
                })?
                .value;
            self.apply_attribute_to_node(pending.node, "value", value.as_deref())?;
            self.apply_attribute_to_node(
                pending.node,
                STATE_ATTRIBUTE,
                Some(PipeWireControlState::Pending.as_str()),
            )?;
            self.pending_action = Some(LiveAction::PipeWireAudio(PipeWireControlRequest {
                control: pending.control.clone(),
                target: pending.target.clone(),
                operation: pending.operation,
                volume: Some(desired),
            }));
            pending.last_desired = Some(desired);
            self.resolve();
        }
        self.pressed_range = Some(pending);
        Ok(changed)
    }

    pub(super) fn record_range_authoritative(
        &mut self,
        node: ExperimentalNodeIdentity,
        value: Option<String>,
    ) {
        if let Some(pending) = self
            .pressed_range
            .as_mut()
            .filter(|pending| pending.node == node)
        {
            pending.authoritative_value = value;
        }
    }

    // Blitz tracks focus, hover and active state by versioned key. Clear them
    // before retiring a row, while its descendants still exist.
    pub(super) fn cancel_input_in_removed_slots(&mut self, slots: &[blitz_dom::NodeId]) {
        if self.scroll_hover.is_some_and(|slot| slots.contains(&slot)) {
            self.clear_scroll_hover();
        }
        if self.scroll_active.is_some_and(|slot| slots.contains(&slot)) {
            self.clear_scroll_active();
        }
        if self
            .keyboard_focus
            .is_some_and(|node| slots.contains(&node.slot))
        {
            self.clear_keyboard_focus();
        }
        if self
            .document
            .get_hover_node_id()
            .is_some_and(|slot| slots.contains(&slot))
        {
            self.document.clear_hover();
        }
        if self
            .pressed_action
            .as_ref()
            .is_some_and(|action| slots.contains(&action.node.slot))
        {
            self.pressed_action = None;
            self.cancel_pointer_press();
        }
        if self
            .pressed_range
            .as_ref()
            .is_some_and(|range| slots.contains(&range.node.slot))
        {
            self.pressed_range = None;
            self.pending_action = None;
            self.cancel_pointer_press();
        }
    }

    // A default can switch between two writable devices without a disabled
    // transition. Never continue a gesture on the replacement device.
    pub(super) fn reconcile_default_range_targets(
        &mut self,
        sink: Option<&str>,
        source: Option<&str>,
    ) -> Result<bool, RuntimeError> {
        let sink_changed = self.default_range_sink_key.as_deref() != sink;
        let source_changed = self.default_range_source_key.as_deref() != source;
        if sink_changed {
            self.default_range_sink_key = sink.map(str::to_owned);
        }
        if source_changed {
            self.default_range_source_key = source.map(str::to_owned);
        }
        let Some(range) = &self.pressed_range else {
            return Ok(false);
        };
        match range.target {
            PipeWireAudioTarget::DefaultSink if sink_changed => {}
            PipeWireAudioTarget::DefaultSource if source_changed => {}
            _ => return Ok(false),
        }
        // Disabled controls already lost capture. This one remains writable,
        // but the prior node's pending state does not belong to it.
        let node = range.node;
        let mut changed = self.cancel_range_capture(node)?;
        changed |= self.apply_attribute_to_node(
            node,
            STATE_ATTRIBUTE,
            Some(PipeWireControlState::Idle.as_str()),
        )?;
        if changed {
            self.resolve();
        }
        Ok(changed)
    }

    // The control still exists. Restore its last confirmed value and
    // discard only a pending request for this same control.
    pub(super) fn cancel_range_capture(
        &mut self,
        identity: ExperimentalNodeIdentity,
    ) -> Result<bool, RuntimeError> {
        let Some(range) = self.pressed_range.take_if(|range| range.node == identity) else {
            return Ok(false);
        };
        if matches!(
            self.pending_action.as_ref(),
            Some(LiveAction::PipeWireAudio(request)) if request.control == range.control
        ) {
            self.pending_action = None;
        }
        let changed = self.cancel_pointer_press();
        let restored =
            self.apply_attribute_to_node(identity, "value", range.authoritative_value.as_deref())?;
        Ok(changed || restored)
    }
}

fn checked_point(x: f64, y: f64) -> Result<Point<f32>, RuntimeError> {
    if !x.is_finite() || !y.is_finite() {
        return Err(RuntimeError::InvalidMutationTarget(
            "pointer coordinates must be finite".into(),
        ));
    }
    Ok(Point {
        x: x as f32,
        y: y as f32,
    })
}

fn pointer_event(x: f32, y: f32, pressed: bool) -> BlitzPointerEvent {
    BlitzPointerEvent {
        id: BlitzPointerId::MOUSE,
        is_primary: true,
        coords: PointerCoords {
            page_x: x,
            page_y: y,
            client_x: x,
            client_y: y,
            screen_x: x,
            screen_y: y,
        },
        button: MouseEventButton::Main,
        buttons: if pressed {
            MouseEventButtons::Primary
        } else {
            MouseEventButtons::None
        },
        mods: Default::default(),
        details: PointerDetails {
            pressure: if pressed { 0.5 } else { 0.0 },
            ..Default::default()
        },
        element: Point { x, y },
        active_pointers: Default::default(),
    }
}
