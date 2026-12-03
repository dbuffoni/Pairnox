//! Job descriptions and states.

use std::fmt;

use pnxr_ops::{ConflictPolicy, PlanOptions, RetryPolicy, VerifyMode};
use pnxr_vfs::VfsPath;
use serde::{Deserialize, Serialize};

/// Identifier of a job in the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct JobId(pub i64);

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// What a job does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobKind {
    /// Copy sources to a destination.
    Copy,
    /// Move sources to a destination.
    Move,
    /// Delete sources.
    Delete,
    /// Pack sources into the archive file named by the destination.
    Pack,
    /// Copy everything in the archive (the only source) to the destination
    /// folder.
    Unpack,
}

impl JobKind {
    /// The name scripts and the command line use.
    pub fn name(self) -> &'static str {
        match self {
            JobKind::Copy => "copy",
            JobKind::Move => "move",
            JobKind::Delete => "delete",
            JobKind::Pack => "pack",
            JobKind::Unpack => "unpack",
        }
    }

    /// The kind with this name.
    pub fn parse(name: &str) -> Option<JobKind> {
        [JobKind::Copy, JobKind::Move, JobKind::Delete, JobKind::Pack, JobKind::Unpack]
            .into_iter()
            .find(|kind| kind.name() == name)
    }

    /// Whether jobs of this kind need a destination.
    pub fn needs_destination(self) -> bool {
        self != JobKind::Delete
    }

    /// The word of the jobs window ("Copying").
    pub fn doing(self) -> &'static str {
        match self {
            JobKind::Copy => "Copying",
            JobKind::Move => "Moving",
            JobKind::Delete => "Deleting",
            JobKind::Pack => "Packing",
            JobKind::Unpack => "Unpacking",
        }
    }
}

/// What a pack job makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSpec {
    /// The archive format.
    pub format: pnxr_archive::ArchiveFormat,
    /// Compression level, 1 to 9.
    pub level: u32,
    /// Whether the archive is encrypted. The password is never written to
    /// the journal: it is given to the manager with the job and lives in
    /// memory only, so after a restart the job asks to be started again.
    pub encrypted: bool,
}

fn default_auto() -> bool {
    true
}

/// Tunables of a job, stored with it in the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobOptions {
    /// Conflict handling. Background jobs cannot ask, so `Ask` is treated
    /// as `Skip` unless the manager has a resolver.
    pub conflict: ConflictPolicy,
    /// Verification after each copied file.
    pub verify: VerifyMode,
    /// What to preserve.
    pub plan: PlanOptions,
    /// Files copied in parallel within the job (the starting level when
    /// `auto_parallelism` is on).
    pub parallelism: usize,
    /// Let the manager adjust `parallelism` while the job runs, from the
    /// measured throughput. Turned off by choosing a level by hand.
    #[serde(default = "default_auto")]
    pub auto_parallelism: bool,
    /// Retries for transient errors.
    pub retry: RetryPolicy,
    /// Per-job bandwidth limit in bytes/s (0 = only the global limit).
    pub bandwidth_limit: u64,
    /// For delete jobs: move to the recycle bin when the provider has one.
    #[serde(default)]
    pub trash: bool,
}

impl Default for JobOptions {
    fn default() -> Self {
        JobOptions {
            conflict: ConflictPolicy::Skip,
            verify: VerifyMode::Size,
            plan: PlanOptions::default(),
            parallelism: 4,
            auto_parallelism: true,
            retry: RetryPolicy { attempts: 3, ..Default::default() },
            bandwidth_limit: 0,
            trash: false,
        }
    }
}

/// A request for a new job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobSpec {
    /// The kind of work.
    pub kind: JobKind,
    /// Items to work on.
    pub sources: Vec<VfsPath>,
    /// Destination (ignored for deletes).
    pub destination: Option<VfsPath>,
    /// Options.
    pub options: JobOptions,
    /// Higher runs first. Jobs with equal priority run in submission order.
    pub priority: i32,
    /// For pack jobs: what to make.
    #[serde(default)]
    pub pack: Option<PackSpec>,
    /// Start at once, even when the jobs allowed at the same time are
    /// running (quick jobs that should not wait behind big copies, such as a
    /// few files to the trash). The job still shows in the jobs window.
    #[serde(default)]
    pub immediate: bool,
}

impl JobSpec {
    /// A job of `kind` with normal priority.
    pub fn new(
        kind: JobKind,
        sources: Vec<VfsPath>,
        destination: Option<VfsPath>,
        options: JobOptions,
    ) -> Self {
        JobSpec { kind, sources, destination, options, priority: 0, pack: None, immediate: false }
    }

    /// What the job does, without the places: "Copy 3 items", "Move a.txt",
    /// "Delete b.txt".
    pub fn what(&self) -> String {
        let what = match self.sources.as_slice() {
            [one] => one.file_name().unwrap_or("/").to_owned(),
            many => format!("{} items", many.len()),
        };
        match (self.kind, &self.destination) {
            (JobKind::Copy, Some(_)) => format!("Copy {what}"),
            (JobKind::Move, Some(_)) => format!("Move {what}"),
            (JobKind::Pack, Some(_)) => format!("Pack {what}"),
            (JobKind::Unpack, Some(_)) => format!("Unpack {what}"),
            (JobKind::Delete, _) | (_, None) => format!("Delete {what}"),
        }
    }

    /// The folder the items come from (the parent of the first one).
    pub fn source_folder(&self) -> Option<VfsPath> {
        self.sources.first().and_then(|s| s.parent())
    }

    /// A short human-readable description ("Copy 3 items to /backup").
    pub fn title(&self) -> String {
        let what = match self.sources.as_slice() {
            [one] => one.file_name().unwrap_or("/").to_owned(),
            many => format!("{} items", many.len()),
        };
        match (self.kind, &self.destination) {
            (JobKind::Copy, Some(d)) => format!("Copy {what} to {}", d.shown()),
            (JobKind::Move, Some(d)) => format!("Move {what} to {}", d.shown()),
            (JobKind::Pack, Some(d)) => format!("Pack {what} into {}", d.shown()),
            (JobKind::Unpack, Some(d)) => format!("Unpack {what} to {}", d.shown()),
            (JobKind::Delete, _) | (_, None) => format!("Delete {what}"),
        }
    }
}

/// What a finished job did, the same for every kind of job.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct JobReport {
    /// Items done: files copied, moved, packed or deleted.
    pub done: usize,
    /// Items left alone because of the conflict policy.
    pub skipped: usize,
    /// What failed, one line each.
    pub failed: Vec<String>,
    /// Bytes written (read, for a pack).
    pub bytes: u64,
}

/// Lifecycle of a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum JobState {
    /// Waiting for a free slot.
    Queued,
    /// Running now.
    Running,
    /// Stopped by the user; can be resumed.
    Paused,
    /// Finished, every step succeeded or was skipped.
    Completed,
    /// Finished with at least one failed step.
    Failed,
    /// Stopped by the user for good.
    Cancelled,
}

impl JobState {
    /// `true` once the job will never run again.
    pub fn is_final(self) -> bool {
        matches!(self, JobState::Completed | JobState::Failed | JobState::Cancelled)
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            JobState::Queued => "queued",
            JobState::Running => "running",
            JobState::Paused => "paused",
            JobState::Completed => "completed",
            JobState::Failed => "failed",
            JobState::Cancelled => "cancelled",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "queued" => JobState::Queued,
            "running" => JobState::Running,
            "paused" => JobState::Paused,
            "completed" => JobState::Completed,
            "failed" => JobState::Failed,
            "cancelled" => JobState::Cancelled,
            _ => return None,
        })
    }
}

impl fmt::Display for JobState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A snapshot of a job for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobInfo {
    /// Identifier.
    pub id: JobId,
    /// What was requested.
    pub spec: JobSpec,
    /// Current state.
    pub state: JobState,
    /// Total steps in the plan.
    pub total_steps: usize,
    /// Steps finished (done, skipped or failed).
    pub finished_steps: usize,
    /// Total bytes to copy.
    pub total_bytes: u64,
    /// Bytes copied so far (in finished steps).
    pub done_bytes: u64,
    /// Messages of failed steps.
    pub errors: Vec<String>,
}

/// Notifications from the manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEvent {
    /// A job changed state.
    StateChanged {
        /// Which job.
        id: JobId,
        /// New state.
        state: JobState,
    },
    /// A step failed with a transient error and is about to be tried again.
    Retrying {
        /// Which job.
        id: JobId,
        /// The attempt about to start (the first retry is 1).
        attempt: u32,
        /// The most retries allowed.
        attempts: u32,
        /// Why the step failed.
        message: String,
    },
    /// A copy between two servers went directly between them.
    Route {
        /// Which job.
        id: JobId,
        /// `direct` or `reverse`.
        route: String,
    },
    /// The number of files a running job copies at once changed (by hand or
    /// by the automatic tuning).
    ParallelismChanged {
        /// Which job.
        id: JobId,
        /// The new level.
        parallelism: usize,
        /// Whether the automatic tuning is on.
        auto: bool,
    },
    /// Repeated errors with several files at once suggest that a server
    /// only takes this many; the controller keeps to it from now on.
    EndpointLimit {
        /// The server, as `scheme://authority`.
        endpoint: String,
        /// The number of files at once it seems to take.
        limit: usize,
    },
    /// Bytes were written by a job (live progress, not yet journaled).
    Progress {
        /// Which job.
        id: JobId,
        /// Bytes written since the last event.
        bytes: u64,
    },
}
