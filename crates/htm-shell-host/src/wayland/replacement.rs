//! Stage a complete, topology-compatible document set before ownership changes.
use super::*;

// Unmapping destroys the role, not the retained document. Recheck a previously
// opened HTML card at its last real viewport; never test hits at a placeholder.
fn known_viewport(surface: &ShellSurfaceState, standalone: bool) -> Option<(u32, u32)> {
    surface.configures.latest().or_else(|| {
        let size = (
            surface.summary.logical_width,
            surface.summary.logical_height,
        );
        (standalone && size.0 != 0 && size.1 != 0).then_some(size)
    })
}

struct StagedDocument {
    owner: u64,
    output: OutputKey,
    previous: u64,
    generation: u64,
    path: PathBuf,
    runtime: LiveDocument,
    viewport: Option<(u32, u32)>,
    scale: u32,
}

// Compare provider identity and semantic sequence, not clock text or the
// contents of a device list. Only the active event-loop state is sampled.
#[derive(PartialEq, Eq)]
struct ProviderStamp {
    clock: StateValueVersion,
    power: [(StateProviderIdentity, StateValueVersion); 2],
    audio: StateValueVersion,
    mute_guards: [Option<u64>; 2],
    profile_guards: [Option<u64>; 3],
}

impl ProviderStamp {
    fn capture(state: &State) -> Self {
        let clock = state.clock.summary();
        Self {
            clock: State::clock_version(clock.generation, clock.sequence),
            power: state.power_versions(state.battery.current_snapshot()),
            audio: State::pipewire_version(state.pipewire.snapshot()),
            mute_guards: state.mute_guards(),
            profile_guards: state.battery.profile_guards(),
        }
    }
}

// One set of passive projections per replacement. Ordinary provider fanout
// after publication will hydrate any service that starts with the new demand.
#[derive(Default)]
struct Readings {
    versions: Vec<(StateProviderIdentity, StateValueVersion)>,
    text: Vec<(StateBindingKey, String)>,
    tokens: Vec<(StateBindingKey, StateToken)>,
    values: Vec<(StateBindingKey, htm_runtime::NumericValue)>,
    booleans: Vec<(StateBindingKey, Option<bool>)>,
    mute_guards: Option<[Option<u64>; 2]>,
    profile_guards: Option<[Option<u64>; 3]>,
}

impl Readings {
    fn new(
        state: &State,
        stamp: &ProviderStamp,
        clock: &ClockService,
        update: Option<&ClockUpdate>,
        power: bool,
        demand: &PipeWireDemand,
    ) -> Self {
        let mut readings = Self::default();
        if let Some(update) = update {
            readings.versions.push((
                StateProviderIdentity::Clock,
                State::clock_version(clock.summary().generation, update.sequence),
            ));
            if let Some(time) = &update.legacy {
                readings
                    .text
                    .push((StateBindingKey::ClockTime, time.display_text.clone()));
            }
        }
        if power {
            let projections = state.battery.current_snapshot().projections();
            readings.versions.extend(stamp.power);
            readings.booleans.extend(projections.booleans);
            readings.profile_guards = Some(stamp.profile_guards);
            readings.text.extend(projections.text);
            readings.tokens.extend(projections.tokens);
            readings.values.extend(projections.values);
        }
        if !demand.is_empty() {
            let projections = State::pipewire_projections(
                state.pipewire.snapshot(),
                demand,
                &state.pipewire.peak_projections(),
            );
            readings
                .versions
                .push((StateProviderIdentity::PipeWire, stamp.audio));
            readings.booleans.extend(projections.booleans);
            readings.mute_guards = Some(stamp.mute_guards);
            readings.text.extend(projections.text);
            readings.tokens.extend(projections.tokens);
            readings.values.extend(projections.values);
        }
        readings
    }
}

pub(super) struct Replacement {
    base: Arc<htm_runtime::PackageSnapshot>,
    pub(super) manifest: ValidatedManifest,
    documents: Vec<StagedDocument>,
    clock: ClockService,
    update: Option<ClockUpdate>,
    upower: usize,
    profiles: usize,
    pipewire: PipeWireDemand,
    stamp: Option<ProviderStamp>,
}

impl Replacement {
    fn sample_expired(&mut self, state: &State) -> Result<bool, ShellHostError> {
        let Some(stamp) = &self.stamp else {
            return Ok(false);
        };
        if *stamp != ProviderStamp::capture(state)
            || self
                .documents
                .iter()
                .zip(&state.surfaces)
                .any(|(doc, surface)| {
                    doc.viewport != known_viewport(surface, true)
                        || doc.scale != surface.scale_state.effective_numerator()
                })
        {
            return Ok(true);
        }
        // The *staged* timer is nonblocking. A wakeup with no semantic
        // change rearms it normally; a changed value invalidates the layout.
        Ok(self.clock.poll_fd().is_some()
            && self
                .clock
                .handle_ready()
                .map_err(|error| ShellHostError::Clock(error.to_string()))?
                .is_some())
    }
}

impl State {
    pub(super) fn active_manifest(&self) -> Result<&ValidatedManifest, ShellHostError> {
        let SessionOptions::Manifest(options) = &self.options else {
            return Err(ShellHostError::Manifest(
                "replacement requires a manifest".into(),
            ));
        };
        Ok(&options.manifest)
    }

    #[cfg(test)]
    pub(super) fn prepare_replacement(&self) -> Result<Replacement, ShellHostError> {
        let manifest = self
            .active_manifest()?
            .prepare_replacement()
            .map_err(|error| ShellHostError::Manifest(error.to_string()))?;
        self.stage_replacement(manifest)
    }

    pub(super) fn stage_replacement(
        &self,
        manifest: ValidatedManifest,
    ) -> Result<Replacement, ShellHostError> {
        let current = self.active_manifest()?;
        let mut documents = Vec::with_capacity(self.surfaces.len());
        let mut generation = self.next_instance_generation;
        for surface in &self.surfaces {
            let group = self
                .output_instance_index_by_owner(surface.owner)
                .map(|index| &self.output_instances[index])
                .ok_or_else(|| ShellHostError::Manifest("missing output instance".into()))?;
            let slot = group
                .slots
                .iter()
                .find(|slot| slot.owner == surface.owner && slot.template_id == surface.template_id)
                .ok_or_else(|| ShellHostError::Manifest("surface membership changed".into()))?;
            let template = manifest
                .surface(&slot.template_id)
                .filter(|template| template.kind() == slot.kind)
                .ok_or_else(|| ShellHostError::Manifest("missing replacement template".into()))?;
            generation = generation
                .checked_add(1)
                .ok_or_else(|| ShellHostError::Manifest("document generation exhausted".into()))?;
            let viewport = known_viewport(surface, manifest.is_standalone());
            let (width, height) = viewport
                .unwrap_or_else(|| (1, surface.panel.as_ref().map_or(1, |panel| panel.thickness)));
            let mut runtime = LiveDocument::load_surface_snapshot(
                Arc::clone(manifest.snapshot()),
                template,
                surface.kind.document_kind(),
                width,
                height,
            )?;
            group.bind_document(
                &mut runtime,
                template,
                surface.owner,
                generation,
                surface.scale_state.effective_numerator(),
                surface.scale_state.profile(),
            )?;
            documents.push(StagedDocument {
                owner: surface.owner,
                output: group.key,
                previous: surface.instance_generation,
                generation,
                path: template.document().to_path_buf(),
                runtime,
                viewport,
                scale: surface.scale_state.effective_numerator(),
            });
        }

        let pipewire = Self::pipewire_demand_for(
            documents
                .iter()
                .zip(&self.surfaces)
                .map(|(doc, surface)| (&doc.runtime, surface.mapped)),
        )?;
        let demand =
            RuntimeProviderDemand::from_documents(documents.iter().map(|doc| &doc.runtime));
        let (clock, update) = self
            .clock
            .prepare_replacement(
                demand.clock_subscribers,
                demand.legacy_clock_consumers,
                demand.clock_declarations,
            )
            .map_err(|error| ShellHostError::Clock(error.to_string()))?;
        // Apply all direct readings together before pointer replay or layout
        // checks. No provider connections, subscriptions or active DOM edits.
        let stamp = manifest
            .is_standalone()
            .then(|| ProviderStamp::capture(self));
        let readings = stamp.as_ref().map(|stamp| {
            Readings::new(
                self,
                stamp,
                &clock,
                update.as_ref(),
                demand.upower_subscribers > 0 || demand.profile_subscribers > 0,
                &pipewire,
            )
        });
        let mut outputs = update
            .as_ref()
            .filter(|_| manifest.is_standalone())
            .map(Self::clock_outputs_by_document)
            .unwrap_or_default();
        for (doc, surface) in documents.iter_mut().zip(&self.surfaces) {
            let runtime = &mut doc.runtime;
            if let Some(readings) = &readings
                && !readings.versions.is_empty()
                && (runtime.measurements().binding_count != 0
                    || !runtime.pipewire_demand().is_empty()
                    || outputs.contains_key(&runtime.document_identity().serial))
            {
                let clocks = outputs
                    .remove(&runtime.document_identity().serial)
                    .unwrap_or_default();
                runtime.apply_provider_batch(ProviderUpdateBatch {
                    versions: &readings.versions,
                    text: &readings.text,
                    tokens: &readings.tokens,
                    values: &readings.values,
                    booleans: &readings.booleans,
                    standalone_mute_guards: readings.mute_guards,
                    standalone_profile_guards: readings.profile_guards,
                    clocks: &clocks,
                    ..Default::default()
                })?;
            }
            // Wayland button events have no coordinates. Re-hit the new layout
            // without carrying a target or capture over from the old document.
            if self.pointer_focus == Some(surface.owner)
                && surface.mapped
                && surface.desired_mapped
                && let Some((x, y)) = surface
                    .runtime
                    .as_ref()
                    .and_then(LiveDocument::pointer_position)
            {
                runtime.pointer_move(x, y)?;
            }
            if manifest.is_standalone() && doc.viewport.is_some() {
                runtime.validate_standalone_input()?;
            }
        }
        Ok(Replacement {
            base: Arc::clone(current.snapshot()),
            manifest,
            documents,
            clock,
            update,
            upower: demand.upower_subscribers,
            profiles: demand.profile_subscribers,
            pipewire,
            stamp,
        })
    }

    /// Synchronous event-loop boundary. No dispatch, waits or fallible admission
    /// after ownership changes. Provider events use normal live containment.
    pub(super) fn commit_replacement(
        &mut self,
        mut next: Replacement,
    ) -> Result<(), ShellHostError> {
        if !Arc::ptr_eq(&next.base, self.active_manifest()?.snapshot())
            || next.documents.len() != self.surfaces.len()
            || next
                .documents
                .iter()
                .zip(&self.surfaces)
                .any(|(doc, surface)| {
                    (doc.owner, doc.output, doc.previous)
                        != (
                            surface.owner,
                            surface.output_key,
                            surface.instance_generation,
                        )
                })
        {
            return Err(ShellHostError::Manifest(
                "replacement target changed".into(),
            ));
        }

        // One bounded retry from the same immutable files. Never spin on a
        // fast Clock or swap a layout validated against expired readings.
        if next.sample_expired(self)? {
            next = self.stage_replacement(next.manifest)?;
            if next.sample_expired(self)? {
                return Err(ShellHostError::Manifest(
                    "native readings changed again during layout; previous desktop retained, save again to retry".into(),
                ));
            }
        }
        let SessionOptions::Manifest(options) = &mut self.options else {
            unreachable!("active_manifest checked above");
        };
        options.manifest = next.manifest;
        for (surface, doc) in self.surfaces.iter_mut().zip(next.documents) {
            #[cfg(feature = "gpu-renderer")]
            if let Some(gpu) = &mut self.gpu {
                gpu.retire_document(RenderSurfaceId {
                    instance: surface.owner,
                    generation: surface.role_generation,
                });
            }
            self.next_instance_generation = doc.generation;
            surface.instance_generation = doc.generation;
            surface.document = Some(doc.path);
            surface.package_snapshot = Some(Arc::clone(options.manifest.snapshot()));
            surface.runtime = Some(doc.runtime);
            surface.last_click_count = 0;
            surface.presentation_failed = false;
            surface.pending_binding_mutation_started = None;
            surface.binding_commit_started = None;
            surface.awaiting_replacement_commit = true;
            // Keep the sole outstanding native callback as a throttle. It
            // releases that commit only, never consuming the new dirty bit.
            if surface.desired_mapped {
                surface.scheduler.mark_dirty();
            } else {
                surface.scheduler.stop_scheduling();
            }
        }

        self.pipewire.retire_document_requests();
        self.battery.retire_document_requests();
        self.clock = next.clock;
        if let Some(update) = next.update {
            self.fanout_clock_update(&update);
        }
        // Every consumer is new, even when counts haven't changed.
        let power = self
            .battery
            .set_subscriber_counts(next.upower, next.profiles);
        if next.upower > 0 || next.profiles > 0 {
            self.fanout_battery_snapshot(
                &power.unwrap_or_else(|| self.battery.current_snapshot().clone()),
            );
        }
        self.apply_pipewire_demand(next.pipewire);
        Ok(())
    }
}
