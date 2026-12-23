# rpm 打包 spec（CI 中由 rpmbuild 使用，版本经 --define "ver N.N.N" 传入）
# BUILDROOT 已由 CI 预先布好（复用 deb 的 dist/stage/usr 树）
%global debug_package %{nil}
%define __os_install_post %{nil}

Name:           clash-verge-cust
Version:        %{ver}
Release:        1
Summary:        Clash GUI in Rust (port of Clash Verge Rev)
License:        GPL-3.0-or-later
AutoReqProv:    no

%description
Clash Verge Cust — pure-Rust port of Clash Verge Rev, with mihomo sidecar,
subscription management, proxy groups, traffic/connection monitoring, tray.

%files
%attr(755,root,root) /usr/bin/clash-verge-cust
%attr(755,root,root) /usr/bin/verge-mihomo
/usr/share/applications/clash-verge-cust.desktop
/usr/share/icons/hicolor/256x256/apps/clash-verge-cust.png
/usr/share/clash-verge-cust/resources
/usr/share/clash-verge-cust/resources/*
