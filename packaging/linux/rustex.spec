# Packs programs that are already built: see rpm.sh. Libraries the programs
# link to are found by rpm itself; those that are only loaded while running
# are listed here.
%global debug_package %{nil}
%global __brp_strip_static_archive %{nil}

Name:           rustex
Version:        %{rustex_version}
Release:        1%{?dist}
Summary:        Editor for LaTeX and Typst
License:        GPL-3.0-or-later
# Without any of these fonts the interface cannot start.
Requires:       dejavu-sans-fonts
Requires:       dejavu-sans-mono-fonts
Requires:       hicolor-icon-theme
Requires:       libglvnd-egl
Requires:       libwayland-client
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       vulkan-loader
# Drawing without Vulkan or without a graphics card, and the system's file
# dialogs.
Recommends:     mesa-libEGL
Recommends:     mesa-vulkan-drivers
Recommends:     xdg-desktop-portal

%description
Rustex writes LaTeX and Typst documents with a live preview, builds LaTeX
without a TeX installation, chats with AI agents, and lets people work on a
project together, straight between their computers.

%package -n rustex-node
Summary:        Server that keeps Rustex projects available
License:        GPL-3.0-or-later

%description -n rustex-node
rustex-node keeps Rustex projects available when nobody who works on them is
online, on a Raspberry Pi, a NAS or a rented server.

%install
cp -a %{staged}/app/. %{buildroot}/
cp -a %{staged}/node/. %{buildroot}/
install -Dm644 %{licence} %{buildroot}%{_licensedir}/%{name}/LICENSE
install -Dm644 %{licence} %{buildroot}%{_licensedir}/rustex-node/LICENSE

%files
%{_licensedir}/%{name}/LICENSE
%{_bindir}/rustex
%{_datadir}/applications/rustex.desktop
%{_datadir}/icons/hicolor/scalable/apps/rustex.svg
%{_datadir}/icons/hicolor/256x256/apps/rustex.png

%files -n rustex-node
%{_licensedir}/rustex-node/LICENSE
%{_bindir}/rustex-node
%{_prefix}/lib/systemd/system/rustex-node.service
