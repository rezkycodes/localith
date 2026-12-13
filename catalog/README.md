# Localith engine catalog

This directory is the bundled source of truth for "what can I install on this
host". The application compiles `engines-v3.json` (`schema_version: 3`) into
the binary and refreshes it in the background. Older schema files are kept
frozen so already-released clients never break:

- `engines.json` (`schema_version: 1`) is kept frozen for early `v0.1.x` clients
  whose UI does not render EOL/status badges or the "Only show latest versions"
  filter.
- `engines-v2.json` (`schema_version: 2`) continues to be refreshed daily for
  released `v0.1.3` and `v0.1.4` clients, derived automatically from
  `engines-v3.json` with every v3-only engine (`redis`, `rustfs`, `mongodb`), `deb`
  artifact, and `license` field stripped. Empirically verified against an
  archived `v0.1.4` tree (`cargo xtask catalog validate`): a `v0.1.4` client
  rejects the entire file on either an unknown engine (`unknown engine "redis"`)
  or an unknown archive format (`unknown archive format: deb`), causing daily
  refresh to degrade to `Stale`/`Offline`. Deriving v2 from v3 keeps released
  `v0.1.3`/`v0.1.4` clients receiving PostgreSQL, MySQL, MariaDB, and Valkey
  patch updates without seeing Redis, RustFS, or `.deb` entries (guarded by
  regression tests in `xtask`).
- **Tolerant schema-3 runtime parser:** starting in `v0.2.0`, runtime clients
  reading `schema_version: 3` skip entries whose engine key or archive format
  they do not recognise (plus artifacts belonging to a skipped version), count
  and log the skips via `tracing::warn!`, and load all known entries normally.
  Malformed entries belonging to *known* engines remain hard errors, and
  `cargo xtask catalog validate` (used in CI) remains strict so typos still fail
  CI.

None of these files is edited by hand.

## Generating and validating

```sh
# Rebuild the v3 catalog and derived v2 catalog (HTTPS; needs network, and GITHUB_TOKEN for PostgreSQL).
cargo xtask catalog build --output catalog/engines-v3.json --compat-v2-output catalog/engines-v2.json

# Validate either catalog file offline (schema 2 or schema 3; used in CI).
cargo xtask catalog validate --file catalog/engines-v3.json
cargo xtask catalog validate --file catalog/engines-v2.json
```

The builder output is deterministic: entries are sorted, every artifact carries a
SHA-256 and a non-zero size, and the file ends with a trailing newline. A catalog
that fails validation is never published and never replaces a good cache.

## Scope

`engines.json` currently contains:

- **PostgreSQL** 19.0.0, 18.7.0 / 18.6.0, 17.12.0 / 17.11.0, 16.16.0 / 16.15.0,
  15.20.0 / 15.19.0 and 14.25.0 from `theseus-rs/postgresql-binaries`, for all
  six `(os, arch)` targets. Each Linux build carries `min_glibc`, measured by
  the builder from the archive itself: the highest `GLIBC_x.y` that any ELF file
  in it (including bundled `libstdc++`) requires. The client hides a build whose
  floor is above the host glibc, so on Ubuntu 22.04 (glibc 2.35) the 2.36 builds
  are not offered. Builds 15 to 18 for glibc 2.34 need the system `libxml2`,
  which the `.deb` and `.rpm` packages declare as a dependency. Measured floors
  are reused for unchanged archives (same URL and SHA-256); a new archive is
  downloaded once and scanned.
- **Valkey** 9.2.0, 8.1.12, 8.0.13 and 7.2.16 from `download.valkey.io`, for
  Linux `x86_64` and `aarch64`, in the **`jammy`** build only (glibc >= 2.34).
- **Redis** 7.4.12 from the official APT repository `https://packages.redis.io/deb`
  (`redis-tools` `7.4.12-1rl1~jammy1`, `.deb`, glibc >= 2.34), for Linux
  `x86_64` and `aarch64` only. Redis 7.0 is EOL and not offered; no Windows
  build exists. Redis 7.4 is dual-licensed **RSALv2 / SSPLv1** (recorded in the
  catalog `license` field); Localith does not host or redistribute Redis and
  points users' machines directly at Redis's official package.
- **MySQL** 26.10.0, 9.7.4, 8.4.13 and 8.0.46 (EOL), Linux `x86_64` (the minimal
  tarball), macOS and Windows `x86_64`.
- **MariaDB** 13.1.2, 12.3.4, 11.8.10, 11.4.14 and 10.11.20, Linux `x86_64` and
  Windows `x86_64` only.
- **RustFS** 1.0.7 (Apache-2.0, minimum allowed `>= 1.0.6`, stable releases
  only, never `-latest`) from `https://github.com/rustfs/rustfs/releases`:
  Linux `x86_64` and `aarch64` static musl `.zip` builds (no shared-library
  preflight needed) and Windows `x86_64` `.zip`.
- **MongoDB** 9.0.8, 8.0.38 and 7.0.48 (the latest patch of each LTS line,
  `production_release` entries only) from `https://downloads.mongodb.org/full.json`:
  the **`ubuntu2204`** `targeted` build (lowest glibc) on Linux `x86_64` and
  `aarch64`, and the Windows `x86_64` `base` `.zip`. macOS is deferred, so no
  `macos` artifact is emitted. The MongoDB Linux build dynamically links
  `libcurl.so.4` and `libssl.so.3`, and its x86_64 binary needs a CPU with AVX;
  the adapter preflights both. `full.json` carries the upstream SHA-256 but no
  size, so the builder downloads each archive once to record the size and confirm
  the published hash.

### Why some targets are absent (never faked)

The catalog only lists a combination whose artifact upstream really publishes
(PRD D-24); everything else is reported as "not available on this platform" by
the read model, not by an invented URL.

- **MariaDB**: the project publishes no macOS build and no arm64 Linux tarball,
  so neither is listed. It also links `libcrypt.so.1`, which some current hosts
  lack; that is a runtime concern, not a catalog one.
- **MySQL**: Oracle's `minimal` Linux build exists only for `x86_64` (there is
  no `linux-glibc2.28-aarch64-minimal.tar.xz`), so arm64 Linux is not listed.
  The macOS builds are `macos15` only.

### Why Valkey `noble` is not published yet

`download.valkey.io` (CloudFront) has been observed serving **two different
objects for the same `noble` URL depending on `Accept-Encoding`**: a stale
cached object for `identity` and a fresh one for `gzip`, each with its own
matching `.sha256` sidecar. Pinning either hash would fail verification on every
install the moment the cache flips.

The builder reads the sidecar and the `HEAD` size under both encodings and fails
the build if they differ, so `noble` is excluded until upstream settles. Nothing
is lost: `jammy` has the lowest glibc floor (2.34) and runs wherever `noble`
(2.38) does, and its objects agree across encodings. Re-enabling `noble` is a data
change to `WAVE_ONE_VARIANTS` in `sources/valkey.rs` once the objects agree.

## Integrity

- **PostgreSQL**: the builder reads the per-asset `.sha256` sidecar published with
  each release asset.
- **Valkey**: the builder reads the per-asset `.sha256` sidecar from
  `download.valkey.io`, under both `identity` and `gzip`.
- **MariaDB**: the builder uses `checksum.sha256sum` from the
  `downloads.mariadb.org` REST API. The API reports `size: null` for the server
  tarballs, so the builder resolves the size with a `HEAD` on the HTTPS URL; the
  API's `http://` download URL is upgraded to `https://` before it is recorded.
- **MySQL**: Oracle publishes no SHA-256, only `.md5` and a GPG signature. The
  builder downloads the archive once, computes the SHA-256 and cross-checks the
  `.md5` sidecar before recording the hash. No checksum means no entry.
- **Redis**: the builder fetches `dists/jammy/InRelease` and
  `dists/jammy/main/binary-{amd64,arm64}/Packages.gz` over HTTPS (`rustls`),
  verifies that each `Packages.gz` matches the SHA-256 and byte size listed in
  `InRelease`, parses the `redis-tools` `7.4.12-1rl1~jammy1` stanza, and
  cross-checks the pinned `pool/` `.deb` by downloading and hashing it (reusing
  an existing catalog entry when `(engine, version, url)` and its verified hash
  and size are unchanged). Residual trust assumption: `InRelease` is verified
  via HTTPS/CA trust rather than offline OpenPGP signature verification, to
  avoid adding a heavy OpenPGP dependency.

- **RustFS**: the builder queries `rustfs/rustfs` GitHub releases over HTTPS,
  selects the latest stable release `>= 1.0.6` (currently `1.0.7`, released
  `2026-11-26`, excluding drafts, prereleases, `-preview` tags, and `-latest.zip`
  assets), reads `SHA256SUMS`, and cross-checks each target `.zip` by
  downloading and hashing it (reusing unchanged verified entries from the
  existing catalog). GitHub lists 43 published security advisories for RustFS
  (4 critical, 17 high, 18 medium, 4 low), all patched in `1.0.2` or earlier
  with none listing `1.0.7` as affected (checked `2026-11-27`); because the
  risk is the rate of new findings, Localith pins `>= 1.0.6`, explicitly
  disables the web console (`RUSTFS_CONSOLE_ENABLE=false`) because RustFS
  otherwise binds it to `[::]:9001` by default, verifies loopback-only
  listening sockets on Linux, uses random per-instance credentials, and relies
  on the daily catalog refresh workflow to pick up new patches promptly.

- **MongoDB**: the builder fetches `https://downloads.mongodb.org/full.json`,
  keeps only `production_release` entries, and offers the latest patch of each
  LTS line (9.0, 8.0, 7.0, newest first). Rapid and development lines (8.2, 8.3,
  7.1-7.3, 8.1) are never offered because they are not in the LTS list. Each
  chosen version records the `ubuntu2204` `targeted` `x86_64` and `aarch64`
  builds and the Windows `base` `.zip`; the SHA-256 comes from `full.json` and is
  confirmed by downloading each archive once (reusing an unchanged verified entry
  when `(engine, version, url)` and its hash match) because `full.json` has no
  size field.

### RustFS 1.0.7 (`rustfs/rustfs` GitHub Releases, 2026-11-26)

| Target | URL | Size | SHA-256 |
|---|---|---|---|
| `linux-x86_64` (musl) | `https://github.com/rustfs/rustfs/releases/download/1.0.7/rustfs-linux-x86_64-musl-v1.0.7.zip` | 112 388 130 bytes | `c90a40ba8cdc1468c71029a4d65fdd13449720183d3a8e00bc61ab09fcd448a5` |
| `linux-aarch64` (musl) | `https://github.com/rustfs/rustfs/releases/download/1.0.7/rustfs-linux-aarch64-musl-v1.0.7.zip` | 103 469 869 bytes | `e2c6d45105dd05df2f35547fbebfacf40dfba6ec4f8c31b86e30934faea79e76` |
| `windows-x86_64` | `https://github.com/rustfs/rustfs/releases/download/1.0.7/rustfs-windows-x86_64-v1.0.7.zip` | 121 635 959 bytes | `d8f58a799836d964bd16440a042028d870130288b7c0c0924471983027d8dce8` |

### Redis 7.4.12 Linux (`jammy` APT `redis-tools`, 2026-11-26)

| Arch | URL | Size | SHA-256 |
|---|---|---|---|
| `x86_64` | `https://packages.redis.io/deb/pool/jammy/r/re/redis-tools_7.4.12-1rl1~jammy1_amd64.deb` | 1 586 598 bytes | `42727aa60b3595431055f11ff09c4761f52c237b013ca9d36f5c6328fe0657c2` |
| `aarch64` | `https://packages.redis.io/deb/pool/jammy/r/re/redis-tools_7.4.12-1rl1~jammy1_arm64.deb` | 1 597 148 bytes | `29ed3d4cad317ff75ddf4b1e62be5ccaefa6fbeabf0c166bca58fc4c57f00b50` |

Note: `redis-tools` links `libssl.so.3`, `libcrypto.so.3`, and `libsystemd.so.0`
(max glibc symbol `GLIBC_2.34`). Localith checks for those libraries before start
and prints actionable Debian/Ubuntu (`libssl3`, `libsystemd0`) and Fedora
(`openssl-libs`, `systemd-libs`) install instructions if any are missing.

### MongoDB 9.0.8 / 8.0.38 / 7.0.48 (`downloads.mongodb.org/full.json`, 2026-11-28)

Each version ships the `ubuntu2204` `targeted` build on Linux and the Windows
`base` `.zip`. Sizes are measured from the downloaded archives; the SHA-256 is
the upstream value from `full.json`, confirmed by hashing the download.

**9.0.8**

| Target | URL | Size | SHA-256 |
|---|---|---|---|
| `linux-aarch64` | `https://fastdl.mongodb.org/linux/mongodb-linux-aarch64-ubuntu2204-9.0.8.tgz` | 145 504 771 bytes | `345a1ee1312828d6f2c9af6138c608eade9d32e1443092d16dad31c428840cf5` |
| `linux-x86_64` | `https://fastdl.mongodb.org/linux/mongodb-linux-x86_64-ubuntu2204-9.0.8.tgz` | 155 676 415 bytes | `fdc5b3cb7b8fa653b6199854eef4a987bc0f0b7a8c5d7dd38d41e3200a39748c` |
| `windows-x86_64` | `https://fastdl.mongodb.org/windows/mongodb-windows-x86_64-9.0.8.zip` | 992 283 654 bytes | `ee18c81847efebd869564e8ec42ca37b0cac7fe353c321969c5db16c3b7e4e8e` |

**8.0.38**

| Target | URL | Size | SHA-256 |
|---|---|---|---|
| `linux-aarch64` | `https://fastdl.mongodb.org/linux/mongodb-linux-aarch64-ubuntu2204-8.0.38.tgz` | 99 533 414 bytes | `7748067ac32f03afd9b81297f0830f18b597d14a2212e180299f931d84a9fad7` |
| `linux-x86_64` | `https://fastdl.mongodb.org/linux/mongodb-linux-x86_64-ubuntu2204-8.0.38.tgz` | 105 803 472 bytes | `760c1e5d34e694392c3f94cf417204ba7c24a157d0617f356ba74f93d5f09cd2` |
| `windows-x86_64` | `https://fastdl.mongodb.org/windows/mongodb-windows-x86_64-8.0.38.zip` | 809 171 598 bytes | `85147ae32f9bb9a2e5a0a3875b0ffcc4423ab7a49bc4f75cb4bbc9811883d3de` |

**7.0.48**

| Target | URL | Size | SHA-256 |
|---|---|---|---|
| `linux-aarch64` | `https://fastdl.mongodb.org/linux/mongodb-linux-aarch64-ubuntu2204-7.0.48.tgz` | 82 217 589 bytes | `d29f05cc63488d0a646fb91b2745b4c20c9af63914a1fa4830434c21387bc23d` |
| `linux-x86_64` | `https://fastdl.mongodb.org/linux/mongodb-linux-x86_64-ubuntu2204-7.0.48.tgz` | 87 260 049 bytes | `0412c4e1fad0ae2bb6503ba79c5bdcbd71b09c8a71e04f9173f28d40d101916b` |
| `windows-x86_64` | `https://fastdl.mongodb.org/windows/mongodb-windows-x86_64-7.0.48.zip` | 636 894 850 bytes | `7f2e23e8bdd794fc89179d3e683726e75949020b3e690727a2faf1859df773ac` |

Note: the MongoDB Linux binary links `libcurl.so.4` and `libssl.so.3`
(Debian/Ubuntu `libcurl4`, `libssl3`; Fedora `libcurl`, `openssl-libs`), and its
x86_64 build requires a CPU with **AVX**. Localith preflights both before start
and refuses with a plain-English reason instead of a raw loader error or an
illegal instruction.

### MySQL 8.4.11 Linux x86_64: recorded hash and cross-check (2026-11-22)

This is the one artifact proved end to end on this host (see
`docs/architecture/catalog.md`).

| Field | Value |
|---|---|
| URL | `https://cdn.mysql.com/Downloads/MySQL-8.4/mysql-8.4.11-linux-glibc2.28-x86_64-minimal.tar.xz` |
| Size | 79 777 440 bytes |
| SHA-256 | `383f54e124d5f325d67f0c6912a8f96814eedc761a17ea30112e52fa4cc6b143` |
| upstream `.md5` | `3358302178e35d893f14fc49be542847` |

The SHA-256 was reproduced by a **second, independent download of the same URL
with `curl`** plus `sha256sum`, giving the identical
`383f54e124d5f325d67f0c6912a8f96814eedc761a17ea30112e52fa4cc6b143`; its `md5sum`
also equals the upstream `.md5` above. The builder's own `.md5` cross-check
passes, so a corrupted or substituted archive is rejected before it is recorded.

### MariaDB 11.8.10 Linux x86_64 (2026-11-22)

| Field | Value |
|---|---|
| URL | `https://downloads.mariadb.org/rest-api/mariadb/11.8.10/mariadb-11.8.10-linux-systemd-x86_64.tar.gz` |
| Size | 413 068 258 bytes |
| SHA-256 | `15ca40274597af84fa8f89f8248b37740c5a712c003df80b4c7b32a4486e2027` (from the REST API `checksum.sha256sum`; the downloaded archive's own `sha256sum` matches) |

## Sizes the GUI shows

The `size_bytes` of every artifact is the real archive size reported by the
download source (MySQL/PostgreSQL `HEAD`/sidecar, MariaDB API `checksum`/`HEAD`),
and the downloader enforces it: a response that declares a different length, or a
body that runs past it, fails before extraction
(`crates/core/src/download/fetch/guard.rs`, `ensure_declared_length`).
