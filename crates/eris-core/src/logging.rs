//! Rotating, privacy-preserving logs inside the workspace
//! (spec: `specs/observability/spec.md`).
//!
//! Logs never leave the workspace (`<root>/.eris/logs/`), rotate by
//! size and count so they never grow unbounded, and every entry is
//! scrubbed: no audio content (the API accepts text only), no
//! credentials, no full private paths.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::ErisError;
use crate::workspace::Workspace;

/// Rotation policy: size- and count-based, so logs never grow unbounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogPolicy {
    /// Rotate when the current file reaches this size (bytes).
    pub max_bytes: u64,
    /// Maximum number of rotated files kept (plus the current file).
    pub max_rotated: usize,
}

impl Default for LogPolicy {
    fn default() -> Self {
        Self {
            max_bytes: 1024 * 1024, // 1 MiB
            max_rotated: 3,
        }
    }
}

/// A rotating log appender writing inside `<workspace>/.eris/logs/`.
pub struct RotatingLogger {
    logs_dir: PathBuf,
    policy: LogPolicy,
    current_size: u64,
}

impl RotatingLogger {
    /// Opens (or creates) the logger with the default policy.
    #[must_use]
    pub fn open(ws: &Workspace) -> Self {
        Self::with_policy(ws, LogPolicy::default())
    }

    /// Opens (or creates) the logger with an explicit policy.
    #[must_use]
    pub fn with_policy(ws: &Workspace, policy: LogPolicy) -> Self {
        let logs_dir = ws.logs_dir();
        let _ = fs::create_dir_all(&logs_dir);
        let current = logs_dir.join("eris.log");
        let current_size = fs::metadata(&current).map(|m| m.len()).unwrap_or(0);
        Self {
            logs_dir,
            policy,
            current_size,
        }
    }

    /// Appends one scrubbed, timestamped, leveled entry.
    ///
    /// The message is scrubbed before writing (privacy filter): no
    /// credentials, no full private paths. Audio content can never be
    /// logged — this API accepts text only.
    ///
    /// # Errors
    ///
    /// Returns [`ErisError::PermissionDenied`] when the log cannot be
    /// written inside the workspace.
    pub fn log(&mut self, level: &str, class: &str, message: &str) -> Result<(), ErisError> {
        let line = format!(
            "{} [{}] {class} {}\n",
            now_unix(),
            level.to_ascii_lowercase(),
            scrub(message)
        );
        if self.current_size > 0 && self.current_size + line.len() as u64 > self.policy.max_bytes {
            self.rotate()?;
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.logs_dir.join("eris.log"))
            .map_err(|_| ErisError::PermissionDenied {
                path: self.logs_dir.display().to_string(),
            })?;
        file.write_all(line.as_bytes())
            .map_err(|_| ErisError::PermissionDenied {
                path: self.logs_dir.display().to_string(),
            })?;
        self.current_size += line.len() as u64;
        Ok(())
    }

    /// Shifts `eris.log -> eris.1.log -> ... -> eris.<max>.log`,
    /// discarding the oldest (bounded count).
    fn rotate(&mut self) -> Result<(), ErisError> {
        for i in (1..=self.policy.max_rotated).rev() {
            let src = if i == 1 {
                self.logs_dir.join("eris.log")
            } else {
                self.logs_dir.join(format!("eris.{prev}.log", prev = i - 1))
            };
            let dst = self.logs_dir.join(format!("eris.{i}.log"));
            if src.exists() {
                let _ = fs::remove_file(&dst); // rename across devices safety
                fs::rename(&src, &dst).map_err(|_| ErisError::PermissionDenied {
                    path: dst.display().to_string(),
                })?;
            }
        }
        self.current_size = 0;
        Ok(())
    }
}

/// Current Unix time in seconds.
fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Returns true when the token looks like a credential assignment.
fn is_credential_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    [
        "password=",
        "passwd=",
        "token=",
        "api_key=",
        "apikey=",
        "secret=",
        "credential=",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
}

/// Scrubs one log message (spec: log privacy).
///
/// - Credentials (`password=…`, `token=…`, `api_key=…`, `Bearer …`,
///   URL userinfo) are redacted.
/// - Absolute paths (Unix/Windows/`~`) are replaced with `[path]`
///   (they reveal the user's home layout); workspace-relative paths
///   are not private and survive.
///
/// Audio content cannot appear: callers pass text only (by API design).
#[must_use]
pub fn scrub(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut tokens = message.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        // Credential assignments: keep the key, redact the value.
        if is_credential_token(token) {
            let eq = token.find('=').expect("credential token has '='");
            out.push_str(&token[..=eq]);
            out.push_str("[redacted] ");
            continue;
        }
        // Bearer tokens: the credential is the token that follows.
        if token.eq_ignore_ascii_case("bearer") {
            out.push_str("Bearer ");
            if tokens.next().is_some() {
                out.push_str("[redacted] ");
            }
            continue;
        }
        // URL with userinfo: redact between "//" and "@".
        if token.contains("://")
            && token.contains('@')
            && let Some(scheme_end) = token.find("://")
        {
            let after = scheme_end + 3;
            if let Some(at) = token[after..].find('@') {
                let mut masked = String::from(&token[..after]);
                masked.push_str("[redacted]@");
                masked.push_str(&token[after + at + 1..]);
                out.push_str(&masked);
                out.push(' ');
                continue;
            }
        }
        // Absolute paths reveal the user's home layout.
        if is_absolute_path(token) {
            out.push_str("[path] ");
            continue;
        }
        out.push_str(token);
        out.push(' ');
    }
    out.trim_end().to_string()
}

/// Returns true for absolute paths (Unix, Windows, or `~`-rooted).
fn is_absolute_path(token: &str) -> bool {
    if token.starts_with('/') || token.starts_with("~/") {
        return true;
    }
    // Windows drive letters: C:\ or C:/
    let bytes = token.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

#[cfg(test)]
mod tests {
    /// The privacy filter is the security boundary of the log; these
    /// unit tests pin its core behavior (the integration spec lives in
    /// tests/logging_spec.rs).
    #[test]
    fn scrub_redacts_and_masks() {
        let s = super::scrub("password=hunter2 at /home/x/y.wav");
        assert!(!s.contains("hunter2"));
        assert!(!s.contains("/home/x"));
        assert!(s.contains("[redacted]"));
        assert!(s.contains("[path]"));
    }
}
