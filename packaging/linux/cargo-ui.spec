Name: cargo-ui
Version: @VERSION@
Release: 1%{?dist}
Summary: Build and manage Rust projects with Cargo
License: GPL-3.0-only
URL: https://github.com/slint-ui/cargo-ui
Requires: libwayland-client, libxkbcommon, libxkbcommon-x11
Requires: libX11, libXcursor, libXi, libXrandr, libxcb, hicolor-icon-theme
Recommends: xdg-desktop-portal, cargo
%global debug_package %{nil}

%description
Build Rust projects, manage dependencies and use Cargo from a graphical desktop app.

%install
mkdir -p "%{buildroot}"
cp -a "%{_sourcedir}/tree/." "%{buildroot}/"

%files
%{_bindir}/cargo-ui
%{_datadir}/applications/dev.slint.CargoUI.desktop
%{_datadir}/metainfo/dev.slint.CargoUI.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/dev.slint.CargoUI.svg
%license %{_datadir}/licenses/cargo-ui
