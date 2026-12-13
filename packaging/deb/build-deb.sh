#!/usr/bin/env bash
# Build a .deb package from a prebuilt Localith release binary (F-PKG-04).
#
# Usage:
#   packaging/deb/build-deb.sh [--version <ver>] [--arch <dpkg-arch>] [--output <dir>]
#
# Inputs (env or flags):
#   LOCALITH_BIN   Path to prebuilt release binary
#                 (default: $HOME/.cache/localith-target-gui/release/localith)
#
# The script does NOT compile Localith. It packages a prebuilt binary.
# It does NOT install the resulting package on this machine.
set -euo pipefail

resolve_dir() {
  ( unset CDPATH; cd -- "$1" && pwd -P )
}

script_dir="$(resolve_dir "$(dirname -- "$0")")"
repo_root="$(resolve_dir "$script_dir/../..")"
# shellcheck source=packaging/lib/version.sh
. "$repo_root/packaging/lib/version.sh"
# shellcheck source=packaging/lib/glibc.sh
. "$repo_root/packaging/lib/glibc.sh"

usage() {
  cat >&2 <<'USAGE'
Usage: build-deb.sh [options]
  --version <ver>   Package version (default: git describe --tags --always, v stripped)
  --arch <arch>     dpkg architecture (default: dpkg --print-architecture or amd64)
  --output <dir>    Output directory (default: dist/deb)
  -h, --help        Show help
USAGE
}

VERSION_INPUT=""
ARCH=""
OUTPUT="dist/deb"

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version) [ "$#" -ge 2 ] || { echo "error: --version requires a value" >&2; exit 2; }; VERSION_INPUT="$2"; shift 2 ;;
    --version=*) VERSION_INPUT="${1#--version=}"; shift ;;
    --arch) [ "$#" -ge 2 ] || { echo "error: --arch requires a value" >&2; exit 2; }; ARCH="$2"; shift 2 ;;
    --arch=*) ARCH="${1#--arch=}"; shift ;;
    --output) [ "$#" -ge 2 ] || { echo "error: --output requires a value" >&2; exit 2; }; OUTPUT="$2"; shift 2 ;;
    --output=*) OUTPUT="${1#--output=}"; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; usage; exit 2 ;;
  esac
done

LOCALITH_BIN="${LOCALITH_BIN:-$HOME/.cache/localith-target-gui/release/localith}"

# F2: explicit --version is validated; untagged default becomes 0.0.0~git<hash>.
# F1: prerelease '-' maps to '~' in the package version only (tag/name unchanged).
localith_version_default_or_validate "$VERSION_INPUT" "$repo_root" VERSION_RAW VERSION_PKG VERSION_SNAPSHOT
if [ "$VERSION_SNAPSHOT" = "1" ]; then
  echo "info: snapshot build; package version $VERSION_PKG (raw: $VERSION_RAW)" >&2
fi

if [ -z "$ARCH" ]; then
  if command -v dpkg >/dev/null 2>&1; then
    ARCH="$(dpkg --print-architecture)"
  else
    case "$(uname -m)" in
      x86_64|amd64) ARCH="amd64" ;;
      aarch64|arm64) ARCH="arm64" ;;
      *) echo "error: unsupported architecture $(uname -m); pass --arch" >&2; exit 1 ;;
    esac
  fi
fi

if [ ! -f "$LOCALITH_BIN" ]; then
  echo "error: prebuilt binary not found: $LOCALITH_BIN" >&2
  echo "Set LOCALITH_BIN to a prebuilt release binary. This script does not compile Localith." >&2
  exit 1
fi
if [ ! -x "$LOCALITH_BIN" ]; then
  echo "error: LOCALITH_BIN is not executable: $LOCALITH_BIN" >&2
  exit 1
fi

command -v dpkg-deb >/dev/null 2>&1 || { echo "error: required tool not found: dpkg-deb" >&2; exit 1; }

# Depends are derived from the real binary's DT_NEEDED entries via readelf -d.
# F3: compute libc floor from the binary at build time; never hardcode.
# Every soname must appear in the mapping table below; an unmapped soname is a
# hard error so new dynamic dependencies are never silently dropped.
#
# Debian/Ubuntu package mapping (verified on Ubuntu 22.04 and Debian 12):
#   libc.so.6, libm.so.6, libdl.so.2, libpthread.so.0, librt.so.1,
#   ld-linux-x86-64.so.2, ld-linux-aarch64.so.1 -> libc6 (>= <computed GLIBC max>)
#   libgcc_s.so.1                               -> libgcc-s1 (>= 4.2)
#   libxcb.so.1                                 -> libxcb1
#   libxkbcommon.so.0                           -> libxkbcommon0 (>= 0.5.0)
#   libxkbcommon-x11.so.0                       -> libxkbcommon-x11-0
#   libz.so.1                                   -> zlib1g (>= 1:1.1.4)
#   liblzma.so.5                                -> liblzma5
#   libfreetype.so.6                            -> libfreetype6
#
# Recommends (F4): libvulkan1 for Vulkan, libegl1/libwayland-client0 for
# EGL/Wayland paths loaded by dlopen in the GPUI stack. Not hard Depends:
# GPUI can fall back to X11/xcb; missing optional backends should not block
# install on minimal/headless systems.
case "$ARCH" in
  amd64|arm64) ;;
  *)
    echo "error: unsupported deb arch '$ARCH'; add dependency mapping before building" >&2
    exit 1
    ;;
esac

GLIBC_FLOOR="$(localith_glibc_floor "$LOCALITH_BIN")"
echo "info: computed libc floor from $LOCALITH_BIN: GLIBC_${GLIBC_FLOOR} -> Depends libc6 (>= ${GLIBC_FLOOR})" >&2

derive_deb_depends() {
  local bin="$1" glibc_floor="$2"
  local -a sonames=()
  local line
  while IFS= read -r line; do
    [ -n "$line" ] && sonames+=("$line")
  done < <(readelf -d "$bin" 2>/dev/null | sed -n 's/.*(NEEDED).*Shared library: \[\([^]]*\)\].*/\1/p')

  if [ "${#sonames[@]}" -eq 0 ]; then
    echo "error: could not determine DT_NEEDED libraries from $bin (readelf -d produced no NEEDED entries)" >&2
    return 1
  fi

  local -A seen=()
  local -a pkgs=()
  local soname pkg
  for soname in "${sonames[@]}"; do
    case "$soname" in
      libc.so.6|libm.so.6|libdl.so.2|libpthread.so.0|librt.so.1|ld-linux-x86-64.so.2|ld-linux-aarch64.so.1)
        pkg="libc6 (>= ${glibc_floor})"
        ;;
      libgcc_s.so.1)
        pkg="libgcc-s1 (>= 4.2)"
        ;;
      libxcb.so.1)
        pkg="libxcb1"
        ;;
      libxkbcommon.so.0)
        pkg="libxkbcommon0 (>= 0.5.0)"
        ;;
      libxkbcommon-x11.so.0)
        pkg="libxkbcommon-x11-0"
        ;;
      libz.so.1)
        pkg="zlib1g (>= 1:1.1.4)"
        ;;
      liblzma.so.5)
        pkg="liblzma5"
        ;;
      libfreetype.so.6)
        pkg="libfreetype6"
        ;;
      *)
        echo "error: unmapped DT_NEEDED soname '${soname}' in ${bin}; add it to the Debian dependency table in packaging/deb/build-deb.sh" >&2
        return 1
        ;;
    esac
    if [ -z "${seen[$pkg]+x}" ]; then
      seen[$pkg]=1
      pkgs+=("$pkg")
    fi
  done

  local joined=""
  printf -v joined '%s, ' "${pkgs[@]}"
  printf '%s' "${joined%, }"
}

# ca-certificates: the catalog refresh and runtime downloads are HTTPS and need a
# system trust store; minimal images (ubuntu:22.04) do not ship one.
# libxml2: the PostgreSQL 15-18 builds without a bundled libxml2 link the system
# copy (libxml2.so.2), so it is a package dependency rather than a runtime surprise.
# Ubuntu 26.04 ships the library as libxml2-16 and has no libxml2 candidate, so the
# dependency is an alternative: a plain libxml2 dependency makes the deb uninstallable there.
DEPENDS="$(derive_deb_depends "$LOCALITH_BIN" "$GLIBC_FLOOR"), ca-certificates, libxml2 | libxml2-16"
RECOMMENDS="libvulkan1, libwayland-client0, libegl1"

workdir="$(mktemp -d)"
cleanup() { rm -rf "$workdir"; }
trap cleanup EXIT INT TERM

pkgroot="$workdir/pkg"
install -d -m 0755 \
  "$pkgroot/DEBIAN" \
  "$pkgroot/usr/bin" \
  "$pkgroot/usr/share/applications" \
  "$pkgroot/usr/share/icons/hicolor/scalable/apps" \
  "$pkgroot/usr/share/doc/localith"

install -m 0755 "$LOCALITH_BIN" "$pkgroot/usr/bin/localith"
install -m 0644 "$repo_root/packaging/linux/dev.localith.Localith.desktop" "$pkgroot/usr/share/applications/dev.localith.Localith.desktop"
install -m 0644 "$repo_root/packaging/linux/localith.svg" "$pkgroot/usr/share/icons/hicolor/scalable/apps/localith.svg"
for icon_size in 16 24 32 48 64 128 256 512; do
  install -d -m 0755 "$pkgroot/usr/share/icons/hicolor/${icon_size}x${icon_size}/apps"
  install -m 0644 "$repo_root/packaging/icons/png/localith-${icon_size}.png" \
    "$pkgroot/usr/share/icons/hicolor/${icon_size}x${icon_size}/apps/localith.png"
done

sed \
  -e "s/__VERSION__/$VERSION_PKG/g" \
  -e "s/__ARCH__/$ARCH/g" \
  -e "s/__DEPENDS__/$DEPENDS/g" \
  -e "s/__RECOMMENDS__/$RECOMMENDS/g" \
  "$script_dir/control.template" > "$pkgroot/DEBIAN/control"

installed_size_kb="$(du -sk "$pkgroot/usr" | awk '{print $1}')"
printf 'Installed-Size: %s\n' "$installed_size_kb" >> "$pkgroot/DEBIAN/control"

install -m 0755 "$script_dir/postinst" "$pkgroot/DEBIAN/postinst"
install -m 0755 "$script_dir/postrm" "$pkgroot/DEBIAN/postrm"

# Debian copyright file: includes GPL-3.0-only notice and points at the full
# license text shipped in the same package (COPYING). Third-party notices are
# referenced; the full third-party notice file is shipped when present.
cat > "$pkgroot/usr/share/doc/localith/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Localith
Upstream-Contact: Localith Contributors <noreply@commandcode.ai>
Source: https://github.com/rezkycodes/localith

Files: *
Copyright: 2026 Localith Contributors
License: GPL-3.0-only

License: GPL-3.0-only
 Localith is free software: you can redistribute it and/or modify it under the
 terms of the GNU General Public License version 3 as published by the Free
 Software Foundation.
 .
 Localith is distributed in the hope that it will be useful, but WITHOUT ANY
 WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
 A PARTICULAR PURPOSE. See the GNU General Public License for more details.
 .
 On Debian systems, the complete text of the GNU General Public License version
 3 can be found in /usr/share/common-licenses/GPL-3. A copy of the GPL-3.0-only
 license text is also included in /usr/share/doc/localith/COPYING.gz.
EOF

gzip -9 -n -c "$repo_root/COPYING" > "$pkgroot/usr/share/doc/localith/COPYING.gz"

if [ -f "$repo_root/docs/release/LICENSE-RING-AWSLC-NOTES.md" ]; then
  gzip -9 -n -c "$repo_root/docs/release/LICENSE-RING-AWSLC-NOTES.md" \
    > "$pkgroot/usr/share/doc/localith/LICENSE-RING-AWSLC-NOTES.md.gz"
fi

cat > "$pkgroot/usr/share/doc/localith/changelog.Debian" <<EOF
localith ($VERSION_PKG) unstable; urgency=medium

  * Automated package build.

 -- Localith Contributors <noreply@commandcode.ai>  $(date -R)
EOF
gzip -9 -n -f "$pkgroot/usr/share/doc/localith/changelog.Debian"

mkdir -p "$OUTPUT"
out_file="$OUTPUT/localith_${VERSION_PKG}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$pkgroot" "$out_file" >/dev/null

echo "wrote $out_file"
dpkg-deb -I "$out_file" | sed -n '1,120p'
