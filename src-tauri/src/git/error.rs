use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

/// Every error the Git layer can return. Serialized to the frontend as
/// `{ kind, message, stderr }`; the frontend translates `kind` for the UI.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("git executable not found")]
    NotInstalled,
    #[error("git {found} is older than the minimum supported version 2.30")]
    TooOld { found: String },
    #[error("not a git repository: {0}")]
    NotARepo(String),
    #[error("no repository is open")]
    NoRepo,
    #[error("`git {args}` failed (exit code {code:?})")]
    Failed {
        args: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("operation cancelled")]
    Cancelled,
    #[error("`git {0}` timed out")]
    Timeout(String),
    #[error("another network operation is running")]
    Busy,
    #[error("the branches have diverged; choose merge or rebase")]
    Divergent { stderr: String },
    #[error("push rejected: the remote has commits you don't have")]
    PushRejected { stderr: String },
    #[error("local changes would be overwritten")]
    LocalChanges { stderr: String },
    #[error("branch is not fully merged")]
    NotMerged { stderr: String },
    #[error("the {hook} hook rejected the operation")]
    HookFailed { hook: String, stderr: String },
    #[error("the stash was applied with conflicts and kept")]
    StashConflicts,
    #[error("no remote configured")]
    NoRemote,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("unexpected git output: {0}")]
    Parse(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

impl GitError {
    fn kind(&self) -> &'static str {
        match self {
            Self::NotInstalled => "notInstalled",
            Self::TooOld { .. } => "tooOld",
            Self::NotARepo(_) => "notARepo",
            Self::NoRepo => "noRepo",
            Self::Failed { .. } => "failed",
            Self::Cancelled => "cancelled",
            Self::Timeout(_) => "timeout",
            Self::Busy => "busy",
            Self::Divergent { .. } => "divergent",
            Self::PushRejected { .. } => "pushRejected",
            Self::NotMerged { .. } => "notMerged",
            Self::LocalChanges { .. } => "localChanges",
            Self::HookFailed { .. } => "hookFailed",
            Self::StashConflicts => "stashConflicts",
            Self::NoRemote => "noRemote",
            Self::InvalidInput(_) => "invalidInput",
            Self::Parse(_) => "parse",
            Self::Io(_) => "io",
        }
    }
}

impl Serialize for GitError {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("GitError", 3)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        let stderr = match self {
            Self::Failed { stderr, .. }
            | Self::Divergent { stderr }
            | Self::PushRejected { stderr }
            | Self::NotMerged { stderr }
            | Self::LocalChanges { stderr }
            | Self::HookFailed { stderr, .. } => stderr.as_str(),
            _ => "",
        };
        st.serialize_field("stderr", stderr)?;
        st.end()
    }
}

impl GitError {
    /// Recognizes failures every command can hit (local changes in the way).
    pub fn classify(self) -> GitError {
        match self {
            GitError::Failed { stderr, .. }
                if stderr.contains("would be overwritten by")
                    || stderr.contains("Please commit your changes or stash them") =>
            {
                GitError::LocalChanges { stderr }
            }
            other => other,
        }
    }

    /// Turns a generic failure into `make(stderr)` when its stderr contains `needle`.
    pub fn refine(self, needle: &str, make: fn(String) -> GitError) -> GitError {
        match self {
            GitError::Failed { stderr, .. } if stderr.contains(needle) => make(stderr),
            other => other,
        }
    }
}

pub type Result<T> = std::result::Result<T, GitError>;
