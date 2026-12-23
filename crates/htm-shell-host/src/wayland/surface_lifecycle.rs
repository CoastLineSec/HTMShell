//! Per-role bookkeeping only. Wayland dispatch owns protocol acknowledgements,
//! role replacement, scheduling and presentation.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SurfaceMapState {
    AwaitingConfigure,
    Unmapped,
    PendingMap,
    Mapped,
    Unmapping,
    Closed,
}

impl SurfaceMapState {
    pub(super) fn configured(&mut self, wants_mapping: bool) {
        if *self != Self::Closed {
            *self = if wants_mapping {
                Self::PendingMap
            } else {
                Self::Unmapped
            };
        }
    }

    pub(super) fn request_map(&mut self, configured: bool) {
        if *self != Self::Closed {
            *self = if configured {
                Self::PendingMap
            } else {
                Self::AwaitingConfigure
            };
        }
    }

    pub(super) fn mapped(&mut self) {
        if *self == Self::PendingMap {
            *self = Self::Mapped;
        }
    }

    pub(super) fn begin_unmap(&mut self) {
        if matches!(self, Self::PendingMap | Self::Mapped) {
            *self = Self::Unmapping;
        }
    }

    pub(super) fn finish_unmap(&mut self) {
        if *self == Self::Unmapping {
            *self = Self::Unmapped;
        }
    }

    pub(super) fn close(&mut self) {
        *self = Self::Closed;
    }
}

#[derive(Debug, Default)]
pub(super) struct ConfigureCoalescer {
    latest: Option<(u32, u32)>,
    received: u64,
    presented: u64,
}

impl ConfigureCoalescer {
    pub(super) fn receive(&mut self, width: u32, height: u32) {
        self.latest = Some((width, height));
        self.received = self.received.saturating_add(1);
    }

    pub(super) fn latest(&self) -> Option<(u32, u32)> {
        self.latest
    }

    pub(super) fn mark_presented(&mut self) {
        self.presented = self.presented.saturating_add(1);
    }

    pub(super) fn invalidate_for_unmap(&mut self) {
        self.latest = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{ConfigureCoalescer, SurfaceMapState};
    use crate::scheduler::{FrameScheduler, ScheduleDecision};

    #[test]
    fn configure_coalescing_retains_latest_size_only() {
        let mut coalescer = ConfigureCoalescer::default();
        for width in 800..900 {
            coalescer.receive(width, 600);
        }
        assert_eq!(coalescer.received, 100);
        assert_eq!(coalescer.latest(), Some((899, 600)));
        assert_eq!(coalescer.presented, 0);
        coalescer.mark_presented();
        assert_eq!(coalescer.presented, 1);
    }

    #[test]
    fn outstanding_callback_coalesces_many_configures_into_one_presentation() {
        let mut coalescer = ConfigureCoalescer::default();
        let mut scheduler = FrameScheduler::default();
        let mut allocations = Vec::new();
        scheduler.mark_dirty();
        scheduler.frame_committed();
        for width in 1000..1100 {
            coalescer.receive(width, 700);
            scheduler.mark_dirty();
            assert_eq!(
                scheduler.decision(true, true),
                ScheduleDecision::WaitForFrameCallback
            );
        }
        scheduler.frame_callback_done();
        assert_eq!(scheduler.decision(true, true), ScheduleDecision::Render);
        allocations.push(coalescer.latest().expect("latest configure"));
        coalescer.mark_presented();
        assert_eq!(coalescer.received, 100);
        assert_eq!(coalescer.presented, 1);
        assert_eq!(coalescer.latest(), Some((1099, 700)));
        assert_eq!(allocations, [(1099, 700)]);
    }

    #[test]
    fn reopening_after_unmap_requires_a_fresh_configure() {
        let mut sizes = ConfigureCoalescer::default();
        let mut mapping = SurfaceMapState::AwaitingConfigure;
        sizes.receive(800, 600);
        mapping.configured(true);
        mapping.mapped();
        assert_eq!(mapping, SurfaceMapState::Mapped);

        mapping.begin_unmap();
        sizes.invalidate_for_unmap();
        mapping.finish_unmap();
        assert_eq!(sizes.latest(), None);
        mapping.request_map(sizes.latest().is_some());
        mapping.mapped();
        assert_eq!(mapping, SurfaceMapState::AwaitingConfigure);

        sizes.receive(1024, 768);
        mapping.configured(true);
        mapping.mapped();
        assert_eq!(mapping, SurfaceMapState::Mapped);
        assert_eq!(sizes.latest(), Some((1024, 768)));
    }

    #[test]
    fn transient_mapping_is_idempotent_across_repeated_cycles() {
        let mut mapping = SurfaceMapState::AwaitingConfigure;
        mapping.configured(false);
        assert_eq!(mapping, SurfaceMapState::Unmapped);
        for _ in 0..50 {
            mapping.request_map(true);
            mapping.request_map(true);
            assert_eq!(mapping, SurfaceMapState::PendingMap);
            mapping.mapped();
            assert_eq!(mapping, SurfaceMapState::Mapped);
            mapping.begin_unmap();
            mapping.begin_unmap();
            assert_eq!(mapping, SurfaceMapState::Unmapping);
            mapping.finish_unmap();
            assert_eq!(mapping, SurfaceMapState::Unmapped);
        }
        mapping.close();
        mapping.request_map(true);
        assert_eq!(mapping, SurfaceMapState::Closed);
    }
}
