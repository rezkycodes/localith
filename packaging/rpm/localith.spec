Name:           localith
Version:        %{_localith_version}
Release:        1%{?dist}
Summary:        Local database server manager

License:        GPL-3.0-only
URL:            https://github.com/rezkycodes/localith
Source0:        localith
Source1:        dev.localith.Localith.desktop
Source2:        localith.svg
Source3:        COPYING
Source4:        LICENSE-RING-AWSLC-NOTES.md
Source10:       localith-16.png
Source11:       localith-24.png
Source12:       localith-32.png
Source13:       localith-48.png
Source14:       localith-64.png
Source15:       localith-128.png
Source16:       localith-256.png
Source17:       localith-512.png

# Binary package built from a prebuilt Localith release binary (F-PKG-04).
# The build host does not compile Localith; CI provides the release binary.
%global debug_package %{nil}
%global __strip /bin/true
%global __os_install_post %{nil}

# Runtime dependencies derived from DT_NEEDED (readelf -d) of the release
# binary: libc.so.6, libgcc_s.so.1, libm.so.6, libxcb.so.1,
# libxkbcommon.so.0, libxkbcommon-x11.so.0, libz.so.1, ld-linux-x86-64.so.2.
# Fedora/RHEL package names:
#   libc.so.6, libm.so.6, ld-linux -> glibc
#   libgcc_s.so.1                  -> libgcc
#   libxcb.so.1                    -> libxcb
#   libxkbcommon.so.0              -> libxkbcommon
#   libxkbcommon-x11.so.0          -> libxkbcommon-x11
#   libz.so.1                      -> zlib-ng-compat or zlib (virtual provides)
# Optional runtime backends loaded by dlopen in the GPUI stack (F4):
# Vulkan, EGL, and Wayland client. Not hard Requires: GPUI can fall back to
# X11/xcb; missing optional backends should not block install on minimal/headless
# systems. libvulkan missing is reported with an actionable message (F-SPK-01 AC2).
Requires:       glibc
Requires:       libgcc
Requires:       libxcb
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       zlib
# Trust store for HTTPS catalog refresh and downloads; libxml2 for PostgreSQL
# builds that link the system copy (see packaging/deb/build-deb.sh).
Requires:       ca-certificates
Requires:       libxml2
Recommends:     vulkan-loader
Recommends:     libwayland-client
Recommends:     mesa-libEGL
Obsoletes:      dblocal < 0.5.0
Conflicts:      dblocal < 0.5.0

%description
Localith installs and runs local PostgreSQL, MySQL, MariaDB, and Valkey
servers side by side with no containers and no sudo. It also runs Redis and
RustFS object storage. It keeps engine data under ~/.localith and never
exposes database ports beyond localhost.

%prep
# No source extraction: package is assembled from prebuilt inputs.

%build
# No build: binary is prebuilt.

%install
rm -rf %{buildroot}
install -D -m 0755 %{SOURCE0} %{buildroot}%{_bindir}/localith
install -D -m 0644 %{SOURCE1} %{buildroot}%{_datadir}/applications/dev.localith.Localith.desktop
install -D -m 0644 %{SOURCE2} %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/localith.svg
install -D -m 0644 %{SOURCE10} %{buildroot}%{_datadir}/icons/hicolor/16x16/apps/localith.png
install -D -m 0644 %{SOURCE11} %{buildroot}%{_datadir}/icons/hicolor/24x24/apps/localith.png
install -D -m 0644 %{SOURCE12} %{buildroot}%{_datadir}/icons/hicolor/32x32/apps/localith.png
install -D -m 0644 %{SOURCE13} %{buildroot}%{_datadir}/icons/hicolor/48x48/apps/localith.png
install -D -m 0644 %{SOURCE14} %{buildroot}%{_datadir}/icons/hicolor/64x64/apps/localith.png
install -D -m 0644 %{SOURCE15} %{buildroot}%{_datadir}/icons/hicolor/128x128/apps/localith.png
install -D -m 0644 %{SOURCE16} %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/localith.png
install -D -m 0644 %{SOURCE17} %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/localith.png
install -D -m 0644 %{SOURCE3} %{buildroot}%{_defaultlicensedir}/%{name}/COPYING
if [ -f %{SOURCE4} ]; then
  install -D -m 0644 %{SOURCE4} %{buildroot}%{_defaultlicensedir}/%{name}/LICENSE-RING-AWSLC-NOTES.md
fi

%post
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q %{_datadir}/applications || :
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f %{_datadir}/icons/hicolor || :
fi

%postun
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q %{_datadir}/applications || :
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f %{_datadir}/icons/hicolor || :
fi
if [ "$1" -eq 0 ]; then
  cat >&2 <<'MSG'
localith: Package files removed. User data in ~/.localith was kept intentionally.
MSG
fi

%files
%license %{_defaultlicensedir}/%{name}/COPYING
%license %{_defaultlicensedir}/%{name}/LICENSE-RING-AWSLC-NOTES.md
%{_bindir}/localith
%{_datadir}/applications/dev.localith.Localith.desktop
%{_datadir}/icons/hicolor/scalable/apps/localith.svg
%{_datadir}/icons/hicolor/16x16/apps/localith.png
%{_datadir}/icons/hicolor/24x24/apps/localith.png
%{_datadir}/icons/hicolor/32x32/apps/localith.png
%{_datadir}/icons/hicolor/48x48/apps/localith.png
%{_datadir}/icons/hicolor/64x64/apps/localith.png
%{_datadir}/icons/hicolor/128x128/apps/localith.png
%{_datadir}/icons/hicolor/256x256/apps/localith.png
%{_datadir}/icons/hicolor/512x512/apps/localith.png

%changelog
* %(date '+%a %b %d %Y') Localith Contributors <noreply@commandcode.ai> - %{_localith_version}-1
- Automated package build
