%global debug_package %{nil}
%{!?cargo_target:%global cargo_target target}

Name:           zestshell
Version:        0.1.10
Release:        1%{?dist}
Summary:        Bar, launcher, notifications, wallpaper and settings for Hyprland

License:        MIT AND ISC AND Unicode-3.0
URL:            https://github.com/lemonxah/zestshell
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  rust >= 1.97
BuildRequires:  cargo >= 1.97
BuildRequires:  gcc
BuildRequires:  pkg-config
BuildRequires:  libxkbcommon-devel

Requires:       dbus
Requires:       fontconfig
Requires:       libglvnd-egl
Requires:       libglvnd-gles
Requires:       libwayland-client
Requires:       libwayland-egl
Requires:       mesa-dri-drivers
Requires:       util-linux
Recommends:     (adw-gtk3-theme if gtk3)
Recommends:     NetworkManager
Recommends:     bluez
Recommends:     bubblewrap
Recommends:     cliphist
Recommends:     curl
Recommends:     /usr/bin/ffmpeg
Recommends:     papirus-icon-theme
Recommends:     pavucontrol
Recommends:     polkit
Recommends:     pulseaudio-utils
Recommends:     upower
Recommends:     wl-clipboard
Recommends:     xdg-desktop-portal
Suggests:       hyprland
Suggests:       zestlogin
Suggests:       zestterm
Suggests:       zestwm

%description
zestshell shows the bar, the launcher, the notification centre and the
wallpaper picker. zestwall shows the background. zestshell-settings shows the
settings of zestshell, of the system and of programs that add their own.

%prep
%autosetup -n %{name}-%{version}

%build
export CARGO_TARGET_DIR=%{cargo_target}
export RUSTFLAGS="${RUSTFLAGS/-Cdebuginfo=2/-Cdebuginfo=0}"
cargo build --workspace --release --locked

%install
pkg/stage.sh %{buildroot}%{_prefix} %{cargo_target}/release
install -Dm644 crates/ui/icons/LICENSE LICENSE.lucide
install -Dm644 shell/data/LICENSE LICENSE.unicode

%files
%license LICENSE LICENSE.lucide LICENSE.unicode
%{_docdir}/zestshell
%{_bindir}/zestshell
%{_bindir}/zestshell-settings
%{_bindir}/zestshell-system
%{_bindir}/zestwall
%{_bindir}/zsctl
%{_datadir}/applications/zestshell-settings.desktop
%{_datadir}/dbus-1/services/org.zest.System.service
%{_datadir}/dbus-1/services/org.zest.Term.service
%{_datadir}/dbus-1/services/org.zest.Wallpaper.service
%{_datadir}/zestshell
%{_prefix}/lib/udev/rules.d/70-zestshell.rules
