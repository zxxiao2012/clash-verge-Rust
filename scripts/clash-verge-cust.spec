# rpm 打包 spec（CI 中由 rpmbuild 使用，版本经 --define "ver N.N.N" 传入）
# 兼容 rpm4/rpm6：在 %install 里显式布树（rpm6 会忽略预置的 BUILDROOT，
# 自行拼 BUILD/...-build/BUILDROOT），并显式声明 BuildRoot。
%global debug_package %{nil}
%define __os_install_post %{nil}

Name:           clash-verge-cust
Version:        %{ver}
Release:        1
Summary:        Clash GUI in Rust (port of Clash Verge Rev)
License:        GPL-3.0-or-later
AutoReqProv:    no
BuildRoot:      %{_topdir}/BUILDROOT/%{name}-%{version}-%{release}.%{_arch}

%description
Clash Verge Rust — pure-Rust port of Clash Verge Rev, with mihomo sidecar,
subscription management, proxy groups, traffic/connection monitoring, tray.

%prep

%build

%install
rm -rf "%{buildroot}"
mkdir -p "%{buildroot}"
cp -r "%{_sourcedir}/usr" "%{buildroot}/"

%files
%attr(755,root,root) /usr/bin/clash-verge-cust
%attr(755,root,root) /usr/bin/verge-mihomo
/usr/share/applications/clash-verge-cust.desktop
/usr/share/icons/hicolor/256x256/apps/clash-verge-cust.png
/usr/share/clash-verge-cust/resources
/usr/share/clash-verge-cust/resources/*
