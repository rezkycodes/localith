//! Confirms that an installed PostgreSQL runtime can start on this host.
//!
//! Catalog builds differ in the glibc they were linked against and in the
//! system libraries they do not bundle. Running `postgres --version` is the
//! cheapest honest probe: the dynamic loader fails before `main`, and its
//! message names the missing library or the glibc version it needs.

use std::path::Path;
use std::process::Command;

use crate::engine::shlib::{self, RequiredLib};
use crate::engine::uri::exe_name;
use crate::error::{DblError, Result};

/// Shared libraries a PostgreSQL server build may need from the system.
///
/// The glibc 2.34 builds (15 to 18) bundle none of these; the 2.36 builds bundle
/// their own copies, so the loader only reports the ones a build really lacks.
/// Each entry names the package that provides the soname on Debian/Ubuntu and
/// on Fedora/RHEL.
const POSTGRES_SYSTEM_LIBS: &[RequiredLib] = &[
    RequiredLib {
        soname: "libxml2.so.2",
        debian_package: "libxml2",
        fedora_package: "libxml2",
    },
    RequiredLib {
        soname: "libssl.so.3",
        debian_package: "libssl3",
        fedora_package: "openssl-libs",
    },
    RequiredLib {
        soname: "libcrypto.so.3",
        debian_package: "libssl3",
        fedora_package: "openssl-libs",
    },
    RequiredLib {
        soname: "libgssapi_krb5.so.2",
        debian_package: "libgssapi-krb5-2",
        fedora_package: "krb5-libs",
    },
    RequiredLib {
        soname: "liblz4.so.1",
        debian_package: "liblz4-1",
        fedora_package: "lz4-libs",
    },
    RequiredLib {
        soname: "libzstd.so.1",
        debian_package: "libzstd1",
        fedora_package: "libzstd",
    },
];

/// Runs `postgres --version` from `runtime_dir` and fails with a clear error
/// when the loader refuses the binary.
pub(super) fn check_runtime_can_run(runtime_dir: &Path) -> Result<()> {
    let postgres = runtime_dir.join("bin").join(exe_name("postgres"));
    if !postgres.is_file() {
        // A missing binary has its own error at spawn time; only a present one
        // is probed here.
        return Ok(());
    }
    let output = Command::new(&postgres)
        .arg("--version")
        .output()
        .map_err(|err| DblError::Engine {
            reason: format!("cannot start {}: {err}", postgres.display()),
        })?;
    if output.status.success() {
        return Ok(());
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Err(cannot_run_error(&text))
}

/// The error for a runtime whose server binary failed the `--version` probe.
pub(super) fn cannot_run_error(output: &str) -> DblError {
    if let Some(err) = shlib::loader_failure_error("PostgreSQL", POSTGRES_SYSTEM_LIBS, None, output)
    {
        return err;
    }
    if let Some(glibc) = required_glibc(output) {
        return DblError::Engine {
            reason: format!(
                "this PostgreSQL build needs glibc {glibc} or newer, but this system's glibc is older. Install an older PostgreSQL version, or use a system with glibc {glibc}."
            ),
        };
    }
    let first = output.lines().next().unwrap_or("no output");
    DblError::Engine {
        reason: format!("the PostgreSQL server binary failed to start: {first}"),
    }
}

/// The `MAJOR.MINOR` a loader failure asks for, from a `GLIBC_x.y` version tag.
fn required_glibc(output: &str) -> Option<String> {
    const MARKER: &str = "version `GLIBC_";
    let start = output.find(MARKER)? + MARKER.len();
    let rest = &output[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    let version = rest[..end].trim_end_matches('.');
    (!version.is_empty()).then(|| version.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_libxml2_names_the_package_to_install() {
        let err = cannot_run_error(
            "/r/bin/postgres: error while loading shared libraries: libxml2.so.2: cannot open shared object file: No such file or directory",
        );
        let text = err.to_string();
        assert!(text.contains("libxml2"), "{text}");
    }

    #[test]
    fn glibc_mismatch_names_the_required_version() {
        let err = cannot_run_error(
            "/r/bin/postgres: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.36' not found (required by /r/bin/../lib/libstdc++.so.6)",
        );
        let text = err.to_string();
        assert!(text.contains("glibc 2.36"), "{text}");
    }

    #[test]
    fn required_glibc_reads_only_the_version_tag() {
        assert_eq!(
            required_glibc("version `GLIBC_2.34' not found (required by x)"),
            Some("2.34".to_owned())
        );
        assert_eq!(required_glibc("no version tag here"), None);
    }

    #[test]
    fn unknown_failure_keeps_the_first_line() {
        let err = cannot_run_error("segmentation fault\nmore detail");
        assert!(err.to_string().contains("segmentation fault"), "{err}");
    }
}
