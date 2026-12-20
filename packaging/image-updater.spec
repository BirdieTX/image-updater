# One source package gives four packages for users, plus a shared one:
#
#   image-updater            GTK frontend, rpm-ostree upgrade
#   image-updater-qt         Qt frontend,  rpm-ostree upgrade
#   bootc-updater            GTK frontend, bootc upgrade
#   bootc-updater-qt         Qt frontend,  bootc upgrade
#   image-updater-common     helper, polkit policy, hook and settings dirs
#
# bootc-updater and bootc-updater-qt own the same frontend files as the
# rpm-ostree packages (identical content), so any two of them can be
# installed together.

%global app_id io.github.birdietx.ImageUpdater
%global libexec_dir %{_libexecdir}/image-updater

Name:           image-updater
Version:        0.1.5
Release:        1%{?dist}
Summary:        Graphical system updater for rpm-ostree images (GTK)

# image-updater itself: Apache-2.0
# Bundled Rust crates: see LICENSE.dependencies and cargo-vendor.txt
License:        Apache-2.0 AND MIT AND Unicode-3.0 AND Zlib AND (Apache-2.0 OR MIT) AND (MIT OR Unlicense)
URL:            https://github.com/BirdieTX/image-updater
Source0:        %{url}/archive/v%{version}/%{name}-%{version}.tar.gz
# Made with packaging/make-sources.sh (cargo vendor).
Source1:        %{name}-%{version}-vendor.tar.xz

BuildRequires:  cargo-rpm-macros >= 24
BuildRequires:  gcc
BuildRequires:  gcc-c++
BuildRequires:  pkgconfig(gtk4)
BuildRequires:  glib2-devel
BuildRequires:  pkgconfig(libadwaita-1)
BuildRequires:  qt6-rpm-macros
BuildRequires:  qt6-qtbase-devel
BuildRequires:  qt6-qtdeclarative-devel
BuildRequires:  desktop-file-utils
BuildRequires:  appstream

Requires:       %{name}-common%{?_isa} = %{version}-%{release}
Requires:       rpm-ostree

%description
A small, single-purpose application to update image-based (atomic) Fedora
systems without a terminal. This package has the GTK (libadwaita) frontend
and uses "rpm-ostree upgrade".

# -------------------------------------------------------------------------
%package        common
Summary:        Shared files for image-updater
License:        Apache-2.0 AND MIT AND (Apache-2.0 OR MIT)
Requires:       polkit
Requires:       hicolor-icon-theme

%description    common
The helper program, polkit policy, settings and hook directories for the
image-updater frontends. Install image-updater, image-updater-qt,
bootc-updater or bootc-updater-qt instead of this package.

# -------------------------------------------------------------------------
%package        qt
Summary:        Graphical system updater for rpm-ostree images (Qt)
Requires:       %{name}-common%{?_isa} = %{version}-%{release}
Requires:       rpm-ostree
# QML modules (QtQuick, Controls, Layouts) are not found by the
# automatic dependency generator.
Requires:       qt6-qtdeclarative%{?_isa}
Requires:       qt6-qtsvg%{?_isa}

%description    qt
A small, single-purpose application to update image-based (atomic) Fedora
systems without a terminal. This package has the Qt (QML) frontend and uses
"rpm-ostree upgrade".

# -------------------------------------------------------------------------
%package        -n bootc-updater
Summary:        Graphical system updater for bootc images (GTK)
Requires:       %{name}-common%{?_isa} = %{version}-%{release}
Requires:       bootc

%description    -n bootc-updater
A small, single-purpose application to update bootc images without a
terminal. This package has the GTK (libadwaita) frontend and uses
"bootc upgrade". It asks for an administrator password with polkit.

# -------------------------------------------------------------------------
%package        -n bootc-updater-qt
Summary:        Graphical system updater for bootc images (Qt)
Requires:       %{name}-common%{?_isa} = %{version}-%{release}
Requires:       bootc
Requires:       qt6-qtdeclarative%{?_isa}
Requires:       qt6-qtsvg%{?_isa}

%description    -n bootc-updater-qt
A small, single-purpose application to update bootc images without a
terminal. This package has the Qt (QML) frontend and uses "bootc upgrade".
It asks for an administrator password with polkit.

# -------------------------------------------------------------------------
%prep
%autosetup -n %{name}-%{version} -p1 -a1
%cargo_prep -v vendor

%build
export IMAGE_UPDATER_LIBEXECDIR=%{libexec_dir}
export QMAKE=%{_qt6_qmake}
%cargo_build
%{cargo_license_summary}
%{cargo_license} > LICENSE.dependencies
%{cargo_vendor_manifest}

%install
install -Dpm0755 target/rpm/image-updater        %{buildroot}%{_bindir}/image-updater
install -Dpm0755 target/rpm/image-updater-qt     %{buildroot}%{_bindir}/image-updater-qt
install -Dpm0755 target/rpm/image-updater-helper %{buildroot}%{libexec_dir}/image-updater-helper

for id in %{app_id} %{app_id}.Qt; do
    install -Dpm0644 data/$id.desktop      %{buildroot}%{_datadir}/applications/$id.desktop
    install -Dpm0644 data/$id.metainfo.xml %{buildroot}%{_metainfodir}/$id.metainfo.xml
done
install -Dpm0644 data/%{app_id}.policy %{buildroot}%{_datadir}/polkit-1/actions/%{app_id}.policy
install -Dpm0644 data/icons/app/%{app_id}.svg \
    %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
install -Dpm0644 data/icons/app/%{app_id}-symbolic.svg \
    %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg

install -dm0755 %{buildroot}%{_prefix}/lib/image-updater/conf.d
install -dm0755 %{buildroot}%{_prefix}/lib/image-updater/pre-update.d
install -dm0755 %{buildroot}%{_sysconfdir}/image-updater/conf.d
install -dm0755 %{buildroot}%{_sysconfdir}/image-updater/pre-update.d
install -pm0644 data/conf.d/50-bootc.conf %{buildroot}%{_prefix}/lib/image-updater/conf.d/
install -pm0644 data/image-updater.conf   %{buildroot}%{_sysconfdir}/image-updater/image-updater.conf

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/*.desktop
appstreamcli validate --no-net %{buildroot}%{_metainfodir}/*.metainfo.xml
%cargo_test

# -------------------------------------------------------------------------
%files
%{_bindir}/image-updater
%{_datadir}/applications/%{app_id}.desktop
%{_metainfodir}/%{app_id}.metainfo.xml

%files qt
%{_bindir}/image-updater-qt
%{_datadir}/applications/%{app_id}.Qt.desktop
%{_metainfodir}/%{app_id}.Qt.metainfo.xml

%files -n bootc-updater
%{_bindir}/image-updater
%{_datadir}/applications/%{app_id}.desktop
%{_metainfodir}/%{app_id}.metainfo.xml
%{_prefix}/lib/image-updater/conf.d/50-bootc.conf

%files -n bootc-updater-qt
%{_bindir}/image-updater-qt
%{_datadir}/applications/%{app_id}.Qt.desktop
%{_metainfodir}/%{app_id}.Qt.metainfo.xml
%{_prefix}/lib/image-updater/conf.d/50-bootc.conf

%files common
%license LICENSE LICENSE.dependencies cargo-vendor.txt
%doc README.md docs/HOOKS.md
%dir %{libexec_dir}
%{libexec_dir}/image-updater-helper
%{_datadir}/polkit-1/actions/%{app_id}.policy
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_datadir}/icons/hicolor/symbolic/apps/%{app_id}-symbolic.svg
%dir %{_prefix}/lib/image-updater
%dir %{_prefix}/lib/image-updater/conf.d
%dir %{_prefix}/lib/image-updater/pre-update.d
%dir %{_sysconfdir}/image-updater
%dir %{_sysconfdir}/image-updater/conf.d
%dir %{_sysconfdir}/image-updater/pre-update.d
%config(noreplace) %{_sysconfdir}/image-updater/image-updater.conf

%changelog
* Sat Dec 19 2026 BirdieTX <birdietx@users.noreply.github.com> - 0.1.0-1
- First release as image-updater (based on bluebird-updater 1.0.2)
- Add bootc backend, Qt frontend and pre-update hooks

* Sun Dec 20 2026 BirdieTX <birdietx@users.noreply.github.com> - 0.1.4-11
- Add an app icon