//! Stable error type for the whole crate.
//!
//! Every error carries a stable `LTH-NNNN` code that the UI and the docs can
//! reference, plus a friendly message that never contains a secret.

/// Code for [`DblError::InvalidInput`].
pub const CODE_INVALID_INPUT: &str = "LTH-1001";
/// Code for [`DblError::NotFound`].
pub const CODE_NOT_FOUND: &str = "LTH-1002";
/// Code for [`DblError::AlreadyExists`].
pub const CODE_ALREADY_EXISTS: &str = "LTH-1003";
/// Code for [`DblError::InvalidTransition`].
pub const CODE_INVALID_TRANSITION: &str = "LTH-1004";
/// Code for [`DblError::PortInUse`].
pub const CODE_PORT_IN_USE: &str = "LTH-1005";
/// Code for [`DblError::RuntimeInUse`].
pub const CODE_RUNTIME_IN_USE: &str = "LTH-1006";
/// Code for [`DblError::RuntimeBusy`].
pub const CODE_RUNTIME_BUSY: &str = "LTH-1007";
/// Code for [`DblError::ChecksumMismatch`].
pub const CODE_CHECKSUM_MISMATCH: &str = "LTH-2001";
/// Code for [`DblError::UnsafeArchive`].
pub const CODE_UNSAFE_ARCHIVE: &str = "LTH-2002";
/// Code for [`DblError::UnsafeRuntimePath`].
pub const CODE_UNSAFE_RUNTIME_PATH: &str = "LTH-2003";
/// Code for [`DblError::Io`].
pub const CODE_IO: &str = "LTH-3001";
/// Code for [`DblError::Network`].
pub const CODE_NETWORK: &str = "LTH-3002";
/// Code for [`DblError::Storage`].
pub const CODE_STORAGE: &str = "LTH-3003";
/// Code for [`DblError::RuntimeRemoval`].
pub const CODE_RUNTIME_REMOVAL: &str = "LTH-3004";
/// Code for [`DblError::MigrationBlocked`].
pub const CODE_MIGRATION_BLOCKED: &str = "LTH-3005";
/// Code for [`DblError::MigrationFailed`].
pub const CODE_MIGRATION_FAILED: &str = "LTH-3006";
/// Code for [`DblError::Engine`].
pub const CODE_ENGINE: &str = "LTH-4001";
/// Code for [`DblError::Secret`].
pub const CODE_SECRET: &str = "LTH-5001";
/// Code for [`DblError::Unsupported`].
pub const CODE_UNSUPPORTED: &str = "LTH-6001";
/// Code for [`DblError::Cancelled`].
pub const CODE_CANCELLED: &str = "LTH-7001";
/// Code for [`DblError::NotImplemented`].
pub const CODE_NOT_IMPLEMENTED: &str = "LTH-9001";

/// Convenient result alias used across the crate.
pub type Result<T, E = DblError> = std::result::Result<T, E>;

/// What a [`DblError::EngineLibraryMissing`] knows about the missing libraries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingLibraries {
    /// Display name of the engine, for example `MongoDB`.
    pub engine: &'static str,
    /// Missing sonames, for example `libcurl.so.4`.
    pub libraries: Vec<String>,
    /// Debian / Ubuntu packages to install.
    pub debian_packages: Vec<String>,
    /// Fedora / RHEL packages to install.
    pub fedora_packages: Vec<String>,
    /// Doc page that explains the requirement, if any.
    pub doc: Option<&'static str>,
    /// The original loader line, kept for the log. Empty for a preflight.
    pub detail: String,
}

/// Every failure mode the core can report.
///
/// Payloads carry diagnostic detail for logs only. [`DblError::user_message`]
/// is built from static strings, so it can never leak a password.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DblError {
    /// A value failed validation at a system boundary.
    #[error("invalid input for {field}: {reason}")]
    InvalidInput {
        /// Name of the offending field.
        field: &'static str,
        /// Why the value was rejected. Must not contain secrets.
        reason: String,
    },

    /// The requested entity does not exist.
    #[error("{kind} not found: {name}")]
    NotFound {
        /// Entity kind, for example `instance`.
        kind: &'static str,
        /// Entity name or id.
        name: String,
    },

    /// The entity already exists.
    #[error("{kind} already exists: {name}")]
    AlreadyExists {
        /// Entity kind, for example `instance`.
        kind: &'static str,
        /// Entity name or id.
        name: String,
    },

    /// An operation is not allowed in the current instance status.
    #[error("invalid transition: {from} -> {to}")]
    InvalidTransition {
        /// Current status.
        from: &'static str,
        /// Requested next status.
        to: &'static str,
    },

    /// A TCP port is already bound by another process.
    #[error("port {port} is already in use")]
    PortInUse {
        /// The contested port.
        port: u16,
    },

    /// A downloaded artifact failed SHA-256 verification.
    #[error("checksum mismatch for {artifact}")]
    ChecksumMismatch {
        /// Artifact description, never a secret.
        artifact: String,
    },

    /// An archive entry would escape the extraction directory.
    #[error("unsafe archive entry: {entry}")]
    UnsafeArchive {
        /// The rejected entry path.
        entry: String,
    },

    /// Filesystem failure.
    #[error("io error: {source}")]
    Io {
        /// Underlying error.
        #[from]
        source: std::io::Error,
    },

    /// HTTP or TLS failure.
    #[error("network error: {reason}")]
    Network {
        /// Human readable cause.
        reason: String,
    },

    /// Data migration from DBLocal was blocked because DBLocal is still running.
    #[error("migration blocked: {reason}")]
    MigrationBlocked {
        /// Diagnostic detail for logs.
        reason: String,
    },

    /// Data migration from DBLocal failed; legacy data was left intact.
    #[error("migration failed: {reason}")]
    MigrationFailed {
        /// Diagnostic detail for logs.
        reason: String,
    },

    /// SQLite or state file failure.
    #[error("storage error: {reason}")]
    Storage {
        /// Human readable cause.
        reason: String,
    },

    /// The engine binary failed, or reported an error.
    #[error("engine error: {reason}")]
    Engine {
        /// Human readable cause.
        reason: String,
    },

    /// The engine binary could not load a system shared library.
    ///
    /// Shares [`CODE_ENGINE`] with [`DblError::Engine`]: it is an engine failure
    /// whose friendly message names the missing library and the packages to
    /// install. The payload is built from a fixed package table plus a sanitised
    /// soname, so [`DblError::user_message`] stays safe to display. Boxed to keep
    /// `DblError` small.
    #[error("{}", crate::engine::shlib::library_missing_log_text(.0))]
    EngineLibraryMissing(Box<MissingLibraries>),

    /// Credential storage failed.
    #[error("secret storage error: {reason}")]
    Secret {
        /// Human readable cause. Never the secret itself.
        reason: String,
    },

    /// The platform or build does not support the operation.
    #[error("unsupported: {reason}")]
    Unsupported {
        /// Human readable cause.
        reason: String,
    },

    /// The operation was cancelled by the user.
    #[error("cancelled: {operation}")]
    Cancelled {
        /// Operation that was cancelled.
        operation: String,
    },

    /// The feature is planned but not built yet.
    #[error("not implemented: {0}")]
    NotImplemented(String),

    /// An engine runtime cannot be removed while instances use it.
    #[error("runtime still used by: {}", .users.join(", "))]
    RuntimeInUse {
        /// Names of the instances that use it.
        users: Vec<String>,
    },

    /// An engine runtime is being installed or removed by another operation.
    #[error("runtime is busy: {runtime}")]
    RuntimeBusy {
        /// Runtime identifier.
        runtime: String,
    },

    /// A runtime record points somewhere Localith must not delete.
    #[error("runtime path is not safe to remove: {path}")]
    UnsafeRuntimePath {
        /// The refused path.
        path: String,
    },

    /// An engine runtime could not be removed completely; it can be retried.
    #[error("could not remove the runtime: {reason}")]
    RuntimeRemoval {
        /// Human readable cause.
        reason: String,
    },
}

impl DblError {
    /// Stable, searchable error code shaped `LTH-NNNN`.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput { .. } => CODE_INVALID_INPUT,
            Self::NotFound { .. } => CODE_NOT_FOUND,
            Self::AlreadyExists { .. } => CODE_ALREADY_EXISTS,
            Self::InvalidTransition { .. } => CODE_INVALID_TRANSITION,
            Self::PortInUse { .. } => CODE_PORT_IN_USE,
            Self::ChecksumMismatch { .. } => CODE_CHECKSUM_MISMATCH,
            Self::UnsafeArchive { .. } => CODE_UNSAFE_ARCHIVE,
            Self::Io { .. } => CODE_IO,
            Self::Network { .. } => CODE_NETWORK,
            Self::Storage { .. } => CODE_STORAGE,
            Self::Engine { .. } | Self::EngineLibraryMissing(_) => CODE_ENGINE,
            Self::Secret { .. } => CODE_SECRET,
            Self::Unsupported { .. } => CODE_UNSUPPORTED,
            Self::Cancelled { .. } => CODE_CANCELLED,
            Self::NotImplemented(_) => CODE_NOT_IMPLEMENTED,
            Self::RuntimeInUse { .. } => CODE_RUNTIME_IN_USE,
            Self::RuntimeBusy { .. } => CODE_RUNTIME_BUSY,
            Self::UnsafeRuntimePath { .. } => CODE_UNSAFE_RUNTIME_PATH,
            Self::RuntimeRemoval { .. } => CODE_RUNTIME_REMOVAL,
            Self::MigrationBlocked { .. } => CODE_MIGRATION_BLOCKED,
            Self::MigrationFailed { .. } => CODE_MIGRATION_FAILED,
        }
    }

    /// Friendly message for the UI, safe to display and to copy into an issue.
    ///
    /// The text is static per variant: it never embeds a password, a token or
    /// any other field the caller passed in.
    pub fn user_message(&self) -> String {
        if let Self::EngineLibraryMissing(missing) = self {
            if missing.debian_packages.is_empty() && missing.fedora_packages.is_empty() {
                return crate::strings::engine_library_unavailable(
                    missing.engine,
                    &missing.libraries.join(", "),
                );
            }
            return crate::strings::engine_library_missing(
                missing.engine,
                &missing.libraries.join(", "),
                &missing.debian_packages.join(" "),
                &missing.fedora_packages.join(" "),
                missing.doc,
            );
        }
        if let Self::MigrationFailed { reason } = self {
            return format!("{} ({reason})", crate::strings::ERR_MIGRATION_FAILED);
        }
        let text = match self {
            Self::InvalidInput { .. } => crate::strings::ERR_INVALID_INPUT,
            Self::NotFound { .. } => crate::strings::ERR_NOT_FOUND,
            Self::AlreadyExists { .. } => crate::strings::ERR_ALREADY_EXISTS,
            Self::InvalidTransition { .. } => crate::strings::ERR_INVALID_TRANSITION,
            Self::PortInUse { .. } => crate::strings::ERR_PORT_IN_USE,
            Self::ChecksumMismatch { .. } => crate::strings::ERR_CHECKSUM_MISMATCH,
            Self::UnsafeArchive { .. } => crate::strings::ERR_UNSAFE_ARCHIVE,
            Self::Io { .. } => crate::strings::ERR_IO,
            Self::Network { reason } if is_certificate_failure(reason) => {
                crate::strings::ERR_NETWORK_CERTIFICATE
            }
            Self::Network { .. } => crate::strings::ERR_NETWORK,
            Self::Storage { .. } => crate::strings::ERR_STORAGE,
            Self::Engine { .. } => crate::strings::ERR_ENGINE,
            Self::EngineLibraryMissing(_) => crate::strings::ERR_ENGINE,
            Self::Secret { .. } => crate::strings::ERR_SECRET,
            Self::Unsupported { .. } => crate::strings::ERR_UNSUPPORTED,
            Self::Cancelled { .. } => crate::strings::ERR_CANCELLED,
            Self::NotImplemented(_) => crate::strings::ERR_NOT_IMPLEMENTED,
            Self::RuntimeInUse { .. } => crate::strings::ERR_RUNTIME_IN_USE,
            Self::RuntimeBusy { .. } => crate::strings::ERR_RUNTIME_BUSY,
            Self::UnsafeRuntimePath { .. } => crate::strings::ERR_UNSAFE_RUNTIME_PATH,
            Self::RuntimeRemoval { .. } => crate::strings::ERR_RUNTIME_REMOVAL,
            Self::MigrationBlocked { .. } => crate::strings::ERR_MIGRATION_BLOCKED,
            Self::MigrationFailed { .. } => crate::strings::ERR_MIGRATION_FAILED,
        };
        text.to_owned()
    }

    /// Renders the stable code together with the friendly message.
    ///
    /// This is what the CLI prints, so every failure the user sees can be
    /// searched as `LTH-NNNN`.
    pub fn diagnostic(&self) -> String {
        format!("[{}] {}", self.code(), self.user_message())
    }
}

/// Whether a transport failure text is a TLS certificate-verification failure.
///
/// Matches the wording OpenSSL and rustls put into `reqwest` error chains; a
/// system without a CA bundle reports `unable to get local issuer certificate`
/// or `UnknownIssuer`. Any other failure keeps the generic network message.
pub fn is_certificate_failure(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    [
        "certificate",
        "unknownissuer",
        "unknown issuer",
        "issuer certificate",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

#[cfg(test)]
mod tests {
    #[test]
    fn certificate_failure_names_the_missing_trust_store() {
        let cert = DblError::Network {
            reason: "error sending request: invalid peer certificate: UnknownIssuer".into(),
        };
        assert_eq!(cert.code(), CODE_NETWORK);
        let message = cert.user_message();
        assert!(message.contains("ca-certificates"), "{message}");
        assert!(!message.contains("network connection failed"), "{message}");
    }

    #[test]
    fn plain_network_failure_keeps_the_generic_message() {
        let timeout = DblError::Network {
            reason: "error sending request: operation timed out".into(),
        };
        assert!(timeout.user_message().contains("network connection failed"));
    }

    use super::*;
    use crate::strings;

    fn all_variants() -> Vec<DblError> {
        vec![
            DblError::InvalidInput {
                field: "port",
                reason: "too low".into(),
            },
            DblError::NotFound {
                kind: "instance",
                name: "nope".into(),
            },
            DblError::AlreadyExists {
                kind: "instance",
                name: "dup".into(),
            },
            DblError::InvalidTransition {
                from: "stopped",
                to: "running",
            },
            DblError::PortInUse { port: 5432 },
            DblError::ChecksumMismatch {
                artifact: "postgres.tar.gz".into(),
            },
            DblError::UnsafeArchive {
                entry: "../etc/passwd".into(),
            },
            DblError::Io {
                source: std::io::Error::other("boom"),
            },
            DblError::Network {
                reason: "timeout".into(),
            },
            DblError::Storage {
                reason: "locked".into(),
            },
            DblError::Engine {
                reason: "initdb failed".into(),
            },
            DblError::Secret {
                reason: "keychain locked".into(),
            },
            DblError::Unsupported {
                reason: "windows".into(),
            },
            DblError::Cancelled {
                operation: "install".into(),
            },
            DblError::NotImplemented("catalog".into()),
            DblError::RuntimeInUse {
                users: vec!["app-dev".into()],
            },
            DblError::RuntimeBusy {
                runtime: "rustfs-1.0.7-x86_64".into(),
            },
            DblError::UnsafeRuntimePath {
                path: "/elsewhere".into(),
            },
            DblError::RuntimeRemoval {
                reason: "file in use".into(),
            },
        ]
    }

    #[test]
    fn codes_are_unique_and_well_formed() {
        let mut seen = std::collections::BTreeSet::new();
        for err in all_variants() {
            let code = err.code();
            assert!(
                code.len() == 8
                    && code.starts_with("LTH-")
                    && code[4..].chars().all(|c| c.is_ascii_digit()),
                "malformed code {code}"
            );
            assert!(seen.insert(code), "duplicate code {code}");
            assert!(!err.user_message().is_empty(), "empty message for {code}");
            assert_eq!(err.user_message(), strings_lookup(code));
        }
    }

    fn strings_lookup(code: &str) -> String {
        match code {
            CODE_INVALID_INPUT => strings::ERR_INVALID_INPUT.into(),
            CODE_NOT_FOUND => strings::ERR_NOT_FOUND.into(),
            CODE_ALREADY_EXISTS => strings::ERR_ALREADY_EXISTS.into(),
            CODE_INVALID_TRANSITION => strings::ERR_INVALID_TRANSITION.into(),
            CODE_PORT_IN_USE => strings::ERR_PORT_IN_USE.into(),
            CODE_CHECKSUM_MISMATCH => strings::ERR_CHECKSUM_MISMATCH.into(),
            CODE_UNSAFE_ARCHIVE => strings::ERR_UNSAFE_ARCHIVE.into(),
            CODE_IO => strings::ERR_IO.into(),
            CODE_NETWORK => strings::ERR_NETWORK.into(),
            CODE_STORAGE => strings::ERR_STORAGE.into(),
            CODE_ENGINE => strings::ERR_ENGINE.into(),
            CODE_SECRET => strings::ERR_SECRET.into(),
            CODE_UNSUPPORTED => strings::ERR_UNSUPPORTED.into(),
            CODE_CANCELLED => strings::ERR_CANCELLED.into(),
            CODE_NOT_IMPLEMENTED => strings::ERR_NOT_IMPLEMENTED.into(),
            CODE_RUNTIME_IN_USE => strings::ERR_RUNTIME_IN_USE.into(),
            CODE_RUNTIME_BUSY => strings::ERR_RUNTIME_BUSY.into(),
            CODE_UNSAFE_RUNTIME_PATH => strings::ERR_UNSAFE_RUNTIME_PATH.into(),
            CODE_RUNTIME_REMOVAL => strings::ERR_RUNTIME_REMOVAL.into(),
            other => panic!("unnamed code {other}"),
        }
    }

    #[test]
    fn a_missing_library_keeps_the_engine_code_and_names_the_fix() {
        let err = DblError::EngineLibraryMissing(Box::new(MissingLibraries {
            engine: "MongoDB",
            libraries: vec!["libcurl.so.4".into()],
            debian_packages: vec!["libcurl4".into(), "libssl3".into()],
            fedora_packages: vec!["libcurl".into(), "openssl-libs".into()],
            doc: Some("docs/install/mongodb.md"),
            detail: "mongod: error while loading shared libraries: libcurl.so.4".into(),
        }));
        assert_eq!(err.code(), CODE_ENGINE);
        assert!(
            err.diagnostic()
                .starts_with("[LTH-4001] MongoDB cannot start")
        );
        let text = err.user_message();
        assert!(text.contains("libcurl.so.4"), "{text}");
        assert!(text.contains("sudo apt install libcurl4 libssl3"), "{text}");
        assert!(
            text.contains("sudo dnf install libcurl openssl-libs"),
            "{text}"
        );
        assert!(text.contains("docs/install/mongodb.md"), "{text}");
        assert!(
            err.to_string()
                .contains("error while loading shared libraries")
        );
    }

    #[test]
    fn display_never_contains_payload_secrets() {
        let err = DblError::Secret {
            reason: "keychain locked".into(),
        };
        let text = err.diagnostic();
        assert!(text.contains(CODE_SECRET));
        assert!(text.contains(crate::strings::ERR_SECRET));
        assert!(!text.contains("hunter2"));
    }
}

#[cfg(test)]
mod unavailable_library_tests {
    use super::*;

    #[test]
    fn a_library_with_no_package_here_is_not_sent_to_apt() {
        let err = DblError::EngineLibraryMissing(Box::new(MissingLibraries {
            engine: "PostgreSQL",
            libraries: vec!["libxml2.so.2".into()],
            debian_packages: Vec::new(),
            fedora_packages: Vec::new(),
            doc: None,
            detail: String::new(),
        }));
        let text = err.user_message();
        assert!(text.contains("libxml2.so.2"), "{text}");
        assert!(!text.contains("apt install"), "{text}");
        assert!(!text.contains("dnf install"), "{text}");
    }
}
