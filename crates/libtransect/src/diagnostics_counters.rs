//! Failure names shared by the public counters and the host's log fields.

#[derive(Clone, Copy, Debug)]
pub(crate) enum FailureKind {
    QueueFull,
    Oversize,
    Invalid,
    StoreFailed,
    Shutdown,
    Evicted,
    WriterStopped,
    AfterStore,
    TenantDropped,
}

impl FailureKind {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::QueueFull => "queue_full",
            Self::Oversize => "oversize",
            Self::Invalid => "invalid",
            Self::StoreFailed => "store_failed",
            Self::Shutdown => "shutdown",
            Self::Evicted => "evicted",
            Self::WriterStopped => "writer_stopped",
            Self::AfterStore => "after_store",
            Self::TenantDropped => "tenant_dropped",
        }
    }
}

/// Rejections, losses and tenant attribution warnings for one table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FailureCounts {
    /// The table held the largest share of a full queue.
    pub rejected_queue_full: u64,
    /// Row value bytes exceeded the configured limit.
    pub rejected_oversize: u64,
    /// Rows whose values or tenant shape were invalid.
    pub rejected_invalid: u64,
    /// Queued or in-hand rows lost to a store failure or writer death.
    pub lost_store_failed: u64,
    /// Rows still queued or in hand at the shutdown limit.
    pub lost_shutdown: u64,
    /// Queued rows evicted to admit writes to other tables.
    pub lost_evicted: u64,
    /// Otherwise valid writes made after the writer stopped.
    pub discarded_writer_stopped: u64,
    /// Rows from an unconfirmed stored file deleted by its own run.
    pub lost_after_store: u64,
    /// Accepted writes that supplied at least one extraneous tenant level.
    pub tenant_dropped: u64,
}

impl FailureCounts {
    pub(super) const fn counter(&mut self, kind: FailureKind) -> &mut u64 {
        match kind {
            FailureKind::QueueFull => &mut self.rejected_queue_full,
            FailureKind::Oversize => &mut self.rejected_oversize,
            FailureKind::Invalid => &mut self.rejected_invalid,
            FailureKind::StoreFailed => &mut self.lost_store_failed,
            FailureKind::Shutdown => &mut self.lost_shutdown,
            FailureKind::Evicted => &mut self.lost_evicted,
            FailureKind::WriterStopped => &mut self.discarded_writer_stopped,
            FailureKind::AfterStore => &mut self.lost_after_store,
            FailureKind::TenantDropped => &mut self.tenant_dropped,
        }
    }
}

/// Counts for one table during one run. Replacements still count as stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TableCounters {
    /// Writes admitted by the reporter.
    pub accepted: u64,
    /// Accepted rows successfully stored or superseded by a stored keyed update.
    pub stored: u64,
    /// Accepted rows of a scoped table without its complete tenant path.
    pub unattributed: u64,
    /// Rows deleted following confirmation.
    pub purged: u64,
    /// Rows waiting in the queue, excluding the batch in hand.
    pub queued_now: usize,
    /// Counts for each named failure and dropped-tenant episode.
    pub failures: FailureCounts,
}
