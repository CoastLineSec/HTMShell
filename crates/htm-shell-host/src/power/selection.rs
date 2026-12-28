//! Standalone profile authority is a continuous observed eligibility interval,
//! not just a role or the label currently displayed on a button.
use super::{
    Instant, Message, PowerProfile, PowerService, PowerSnapshot, ProfileRequestDecision, PropMap,
    RawProfilesSnapshot, arg, profile_request_decision, property_rows,
};
use htm_runtime::{
    ExperimentalDocumentIdentity, PipeWireControlIdentity as Control,
    PipeWireControlState as Feedback,
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct ProfileLeases {
    last: u64,
    pub(super) guards: [Option<u64>; 3],
}

impl ProfileLeases {
    pub(super) fn clear(&mut self) {
        self.guards.fill(None);
    }

    pub(super) fn revoke_missing(&mut self, supported: [bool; 3]) {
        for (guard, offered) in self.guards.iter_mut().zip(supported) {
            if !offered {
                *guard = None;
            }
        }
    }

    pub(super) fn refresh(&mut self, snapshot: &RawProfilesSnapshot) {
        if !snapshot.available || snapshot.active_profile.as_deref().is_none_or(str::is_empty) {
            self.clear();
            return;
        }
        let choices = supported(snapshot.profiles.iter().map(String::as_str));
        self.revoke_missing(choices);
        for (guard, offered) in self.guards.iter_mut().zip(choices) {
            if offered
                && guard.is_none()
                && let Some(next) = self.last.checked_add(1)
            {
                self.last = next;
                *guard = Some(next);
            }
        }
    }
}

fn supported<'a>(names: impl Iterator<Item = &'a str>) -> [bool; 3] {
    let mut offers = [false; 3];
    for name in names {
        if let Some(index) = PowerProfile::parse(name).guard_index() {
            offers[index] = true;
        }
    }
    offers
}

// A signal can revoke authority but never issue a new grant by itself.
// Discarding the intermediate signal would miss removal and re-addition
// when the service publishes several changes before its next GetAll reply.
pub(super) fn signal_support(message: &Message) -> Option<[bool; 3]> {
    let Ok((_, changed, invalidated)) = message.read3::<String, PropMap, Vec<String>>() else {
        return Some([false; 3]);
    };
    if invalidated.iter().any(|key| key == "Profiles")
        || (changed.contains_key("ActiveProfile")
            && arg::prop_cast::<String>(&changed, "ActiveProfile").is_none_or(String::is_empty))
    {
        return Some([false; 3]);
    }
    changed.get("Profiles")?;
    Some(
        property_rows(&changed, "Profiles").map_or([false; 3], |rows| {
            supported(
                rows.filter_map(|entry| {
                    arg::prop_cast::<String>(entry, "Profile").map(String::as_str)
                }),
            )
        }),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ProfileAuthority {
    Package,
    Standalone { control: Control, guard: u64 },
}

impl ProfileAuthority {
    fn document(&self) -> Option<ExperimentalDocumentIdentity> {
        match self {
            Self::Package => None,
            Self::Standalone { control, .. } => Some(control.document_generation),
        }
    }
}

#[derive(Default)]
pub(super) struct ProfileRequests {
    active: Option<ProfileAuthority>,
    queued: Option<ProfileAuthority>,
    outcomes: Vec<(Control, u64, Feedback)>,
}

impl ProfileRequests {
    fn report(&mut self, authority: Option<ProfileAuthority>, state: Feedback) {
        if let Some(ProfileAuthority::Standalone { control, guard }) = authority {
            self.outcomes.push((control, guard, state));
        }
    }
}

impl PowerService {
    pub(crate) fn profile_guards(&self) -> [Option<u64>; 3] {
        self.core.profile_leases.guards
    }

    pub(crate) fn take_profile_outcomes(&mut self) -> Vec<(Control, Feedback)> {
        // A later event in this dispatch can revoke and restore the exact
        // same visible choice. Feedback from the old interval is obsolete;
        // the current guard projection already drives unavailability.
        let guards = self.profile_guards();
        std::mem::take(&mut self.selections.outcomes)
            .into_iter()
            .filter_map(|(control, guard, state)| {
                guards.contains(&Some(guard)).then_some((control, state))
            })
            .collect()
    }

    pub(crate) fn retire_profile_document(&mut self, generation: ExperimentalDocumentIdentity) {
        if self
            .selections
            .active
            .as_ref()
            .and_then(ProfileAuthority::document)
            == Some(generation)
        {
            // A Set already on the wire still serializes further writes.
            self.selections.active = None;
        }
        if self
            .selections
            .queued
            .as_ref()
            .and_then(ProfileAuthority::document)
            == Some(generation)
        {
            self.queued_profile = None;
            self.selections.queued = None;
        }
        self.selections
            .outcomes
            .retain(|(control, _, _)| control.document_generation != generation);
    }

    fn valid_profile_origin(&self, profile: PowerProfile, authority: &ProfileAuthority) -> bool {
        let ProfileAuthority::Standalone { guard, .. } = authority else {
            return true;
        };
        self.profile_subscriber_count() > 0
            && profile
                .guard_index()
                .and_then(|index| self.profile_guards()[index])
                == Some(*guard)
    }

    pub(crate) fn request_standalone_profile(
        &mut self,
        profile: PowerProfile,
        control: Control,
        guard: u64,
    ) {
        self.submit_selection(profile, ProfileAuthority::Standalone { control, guard });
    }

    fn submit_selection(&mut self, profile: PowerProfile, authority: ProfileAuthority) {
        if self.select_profile(profile, authority.clone()).is_err() {
            self.core.summary.profile_request_failures =
                self.core.summary.profile_request_failures.saturating_add(1);
            self.selections.report(Some(authority), Feedback::Failed);
        }
    }

    pub(super) fn select_profile(
        &mut self,
        profile: PowerProfile,
        authority: ProfileAuthority,
    ) -> Result<bool, String> {
        if !self.valid_profile_origin(profile, &authority) || self.request_expired(Instant::now()) {
            return Err("profile authorization unavailable".into());
        }
        match profile_request_decision(
            &self.core.snapshot.profiles,
            self.pending_profile,
            self.queued_profile,
            profile,
        )? {
            ProfileRequestDecision::Ignore => {
                // A no-op clears prior error feedback but a duplicate request
                // must not steal the active or queued control's ownership.
                if self.pending_profile.is_none() {
                    self.selections.report(Some(authority), Feedback::Idle);
                }
                return Ok(false);
            }
            ProfileRequestDecision::CancelQueued => {
                self.cancel_selection(Feedback::Idle);
                return Ok(true);
            }
            ProfileRequestDecision::Queue => {
                self.cancel_selection(Feedback::Idle);
                self.queued_profile = Some(profile);
                self.selections.queued = Some(authority.clone());
            }
            ProfileRequestDecision::Send => {
                self.send_selection(profile)?;
                self.pending_profile = Some(profile);
                self.selections.active = Some(authority.clone());
                self.core.summary.profile_requests =
                    self.core.summary.profile_requests.saturating_add(1);
                self.sync_request_deadline();
            }
        }
        self.selections.report(Some(authority), Feedback::Pending);
        Ok(true)
    }

    fn send_selection(&mut self, profile: PowerProfile) -> Result<(), String> {
        #[cfg(test)]
        if self.modeled {
            return Ok(());
        }
        let transport = self
            .transport
            .as_mut()
            .ok_or_else(|| "system-bus transport is unavailable".to_owned())?;
        if !self.core.profile_reply_is_current(
            transport.connection_generation,
            transport.profile_source_generation,
        ) {
            return Err("power profile service owner has changed".into());
        }
        transport.set_profile(profile)
    }

    /// Run after snapshot fanout and any resulting local overlay dismissals.
    pub(crate) fn submit_queued_profile(&mut self) {
        if self.pending_profile.is_none()
            && let Some(profile) = self.queued_profile.take()
            && let Some(authority) = self.selections.queued.take()
        {
            self.submit_selection(profile, authority);
        }
        self.sync_request_deadline();
    }

    pub(super) fn finish_selection(&mut self, confirmed: bool) {
        self.pending_profile = None;
        let active = self.selections.active.take();
        self.selections.report(
            active,
            if confirmed {
                Feedback::Idle
            } else {
                Feedback::Failed
            },
        );
    }

    fn cancel_selection(&mut self, state: Feedback) {
        self.queued_profile = None;
        let queued = self.selections.queued.take();
        self.selections.report(queued, state);
    }

    pub(super) fn lose_profile_owner(&mut self) {
        self.pending_profile = None;
        let active = self.selections.active.take();
        self.selections.report(active, Feedback::Unavailable);
        self.cancel_selection(Feedback::Unavailable);
    }

    pub(super) fn prune_selections(&mut self) {
        if let (Some(profile), Some(origin)) = (self.pending_profile, &self.selections.active)
            && !self.valid_profile_origin(profile, origin)
        {
            let active = self.selections.active.take();
            self.selections.report(active, Feedback::Unavailable);
        }
        if let (Some(profile), Some(origin)) = (self.queued_profile, &self.selections.queued)
            && !self.valid_profile_origin(profile, origin)
        {
            self.cancel_selection(Feedback::Unavailable);
        }
    }

    pub(super) fn request_expired(&self, now: Instant) -> bool {
        self.deadline
            .as_ref()
            .and_then(|deadline| deadline.request_expires)
            .is_some_and(|expires| now >= expires)
    }

    pub(super) fn request_timeout(&mut self) -> Option<PowerSnapshot> {
        self.core.summary.request_timeouts = self.core.summary.request_timeouts.saturating_add(1);
        self.handle_bus_failure("power D-Bus request timed out")
    }
}
