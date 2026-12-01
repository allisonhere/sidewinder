// SPDX-License-Identifier: GPL-2.0-or-later

/// Why a backend call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackendError {
    /// The keyboard is not visible to the backend.
    #[error("keyboard not found: {0}")]
    NotFound(String),
    /// A command ran but did not succeed.
    #[error("{what} failed (exit code {exit_code:?}): {stderr}")]
    CommandFailed {
        /// The command that failed, as text.
        what: String,
        /// Its exit code; `None` when a signal ended it.
        exit_code: Option<i32>,
        /// What it printed on stderr, trimmed.
        stderr: String,
    },
    /// The backend did not answer in time.
    #[error("timed out: {0}")]
    Timeout(String),
    /// Starting a process or using a socket failed.
    #[error("I/O error: {0}")]
    Io(String),
    /// The backend answered with something that breaks the protocol, or a
    /// request does not fit what the backend reported.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// This backend cannot do what was asked, for example a software effect
    /// passed to [`Backend::apply_firmware`](crate::Backend::apply_firmware).
    #[error("unsupported: {0}")]
    Unsupported(String),
}
