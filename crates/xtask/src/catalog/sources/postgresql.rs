//! PostgreSQL builds from `theseus-rs/postgresql-binaries`.

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::glibc::archive_glibc_floor;
use super::helpers::{hex, parse_sha256_sidecar};
use super::tracked::TrackedVersion;
use super::{
    Arch, ArchiveFormat, CatalogArtifact, CatalogDocument, CatalogVersion, Os, Source, SourceError,
};

/// One release as reported by the GitHub Releases API.
#[derive(Debug, Clone, Deserialize)]
pub struct GithubRelease {
    /// Release tag, which is also the version tag.
    pub tag_name: String,
    /// Assets attached to the release.
    #[serde(default)]
    pub assets: Vec<GithubAsset>,
    /// Publish timestamp, RFC 3339.
    #[serde(default)]
    pub published_at: Option<String>,
}

/// One asset of a GitHub release.
#[derive(Debug, Clone, Deserialize)]
pub struct GithubAsset {
    /// File name.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Download URL.
    pub browser_download_url: String,
}

/// `(os, arch)` to the upstream target triple PostgreSQL publishes.
const POSTGRES_TARGETS: [(Os, Arch, &str); 6] = [
    (Os::Linux, Arch::X86_64, "x86_64-unknown-linux-gnu"),
    (Os::Linux, Arch::Aarch64, "aarch64-unknown-linux-gnu"),
    (Os::Macos, Arch::X86_64, "x86_64-apple-darwin"),
    (Os::Macos, Arch::Aarch64, "aarch64-apple-darwin"),
    (Os::Windows, Arch::X86_64, "x86_64-pc-windows-msvc"),
    (Os::Windows, Arch::Aarch64, "aarch64-pc-windows-msvc"),
];

/// Builds PostgreSQL versions and artifacts from a Releases API response.
///
/// Windows ships both `.tar.gz` and `.zip`; the `.zip` is preferred. Since
/// PostgreSQL 14 and 15 publish no `windows-aarch64` asset, an unsupported
/// target is skipped rather than failing the whole build: the picker then just
/// shows that version as unavailable on Windows arm64.
///
/// Every Linux artifact gets its `min_glibc` measured from the archive (see
/// [`linux_glibc_floor`]), so the client can hide builds the host cannot run.
pub fn postgresql_from_releases(
    releases: &[GithubRelease],
    wanted: &[TrackedVersion],
    source: &dyn Source,
    existing: Option<&CatalogDocument>,
) -> Result<(Vec<CatalogVersion>, Vec<CatalogArtifact>), SourceError> {
    let mut versions = Vec::new();
    let mut artifacts = Vec::new();

    for tracked in wanted {
        let version = tracked.version;
        let release = releases
            .iter()
            .find(|release| release.tag_name == version)
            .ok_or_else(|| {
                SourceError::new(format!("upstream has no PostgreSQL release {version}"))
            })?;

        let release_date = release
            .published_at
            .as_deref()
            .map(|stamp| stamp.split('T').next().unwrap_or(stamp).to_owned());
        versions.push(CatalogVersion {
            engine: "postgresql".to_owned(),
            version: version.to_owned(),
            major_line: version.split('.').next().unwrap_or(version).to_owned(),
            release_date,
            eol: tracked.eol,
            line: Some(tracked.line.to_owned()),
            status: tracked.status.map(|status| status.as_str().to_owned()),
            license: None,
        });

        for (os, arch, triple) in POSTGRES_TARGETS {
            let target = Target {
                release,
                version,
                os,
                arch,
                triple,
            };
            let artifact = if os == Os::Windows {
                pg_artifact(&target, "zip", source, existing)?
                    .or(pg_artifact(&target, "tar.gz", source, existing)?)
            } else {
                pg_artifact(&target, "tar.gz", source, existing)?
            };
            match artifact {
                Some(artifact) => artifacts.push(artifact),
                // Windows arm64 is the only target an older line may omit.
                None if os == Os::Windows && arch == Arch::Aarch64 => continue,
                None => {
                    return Err(SourceError::new(format!(
                        "PostgreSQL {version} has no asset for {os}-{arch} ({triple})"
                    )));
                }
            }
        }
    }

    Ok((versions, artifacts))
}

/// One `(version, os, arch)` target of a release, as named upstream.
#[derive(Clone, Copy)]
struct Target<'a> {
    release: &'a GithubRelease,
    version: &'a str,
    os: Os,
    arch: Arch,
    triple: &'a str,
}

fn pg_artifact(
    target: &Target<'_>,
    extension: &str,
    source: &dyn Source,
    existing: Option<&CatalogDocument>,
) -> Result<Option<CatalogArtifact>, SourceError> {
    let Target {
        release,
        version,
        os,
        arch,
        triple,
    } = *target;
    let asset_name = format!("postgresql-{version}-{triple}.{extension}");
    let Some(asset) = release.assets.iter().find(|asset| asset.name == asset_name) else {
        return Ok(None);
    };
    let sha_name = format!("{asset_name}.sha256");
    let sha_asset = release
        .assets
        .iter()
        .find(|asset| asset.name == sha_name)
        .ok_or_else(|| {
            SourceError::new(format!(
                "PostgreSQL {version} asset {asset_name} has no .sha256 sidecar"
            ))
        })?;
    let sidecar = source.get_text(&sha_asset.browser_download_url)?;
    let sha256 = parse_sha256_sidecar(&sidecar, &asset_name)?;
    let format = extension.parse::<ArchiveFormat>().map_err(|_| {
        SourceError::new(format!(
            "unsupported PostgreSQL archive extension {extension}"
        ))
    })?;
    let id = format!("postgresql-{version}-{}-{}", os.as_str(), arch.as_str());
    let min_glibc = match os {
        Os::Linux => Some(linux_glibc_floor(
            &id,
            &asset.browser_download_url,
            &sha256,
            existing,
            source,
        )?),
        _ => None,
    };

    Ok(Some(CatalogArtifact {
        id,
        engine: "postgresql".to_owned(),
        version: version.to_owned(),
        os: os.as_str().to_owned(),
        arch: arch.as_str().to_owned(),
        url: asset.browser_download_url.clone(),
        sha256,
        size_bytes: asset.size,
        format: format.as_str().to_owned(),
        strip_prefix: Some(
            asset_name
                .trim_end_matches(&format!(".{extension}"))
                .to_owned(),
        ),
        min_glibc,
        variant: None,
    }))
}

/// The glibc floor (`MAJOR.MINOR`) of one Linux build.
///
/// A build already in the previous catalog with the same URL and SHA-256 keeps
/// its measured floor, so the daily refresh downloads only new builds. Anything
/// else is downloaded, must hash to the published SHA-256, and is scanned.
pub(super) fn linux_glibc_floor(
    id: &str,
    url: &str,
    sha256: &str,
    existing: Option<&CatalogDocument>,
    source: &dyn Source,
) -> Result<String, SourceError> {
    let reused = existing
        .into_iter()
        .flat_map(|doc| doc.artifacts.iter())
        .find(|artifact| artifact.id == id && artifact.url == url && artifact.sha256 == sha256)
        .and_then(|artifact| artifact.min_glibc.clone());
    if let Some(floor) = reused {
        return Ok(floor);
    }
    let bytes = source.get_bytes(url)?;
    let actual = hex(&Sha256::digest(&bytes));
    if actual != sha256 {
        return Err(SourceError::new(format!(
            "{id} archive hashes to {actual}, but upstream publishes {sha256}"
        )));
    }
    let (major, minor) = archive_glibc_floor(&bytes)?;
    Ok(format!("{major}.{minor}"))
}
