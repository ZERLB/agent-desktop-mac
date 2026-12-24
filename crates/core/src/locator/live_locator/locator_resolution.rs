use super::{LocatorMatch, LocatorResolutionMeta, LocatorStats};
use crate::refs::RefMap;

pub struct LocatorResolution {
    pub matches: Vec<LocatorMatch>,
    pub refmap: Option<RefMap>,
    pub stats: LocatorStats,
    pub meta: LocatorResolutionMeta,
}

impl LocatorResolution {
    /// Whether everything this answer rests on was read well, so that it stands
    /// although the window was not read whole. A call the application did not
    /// answer is part of running out of time, and a failed read otherwise.
    pub(super) fn read_well(&self) -> bool {
        let health = &self.stats.reads.health;
        health.native_read_failures == 0
            && (health.cannot_complete == 0 || health.deadline_exhausted > 0)
            && !super::incomplete_error::has_deterministic_limit(&self.stats)
    }
}
