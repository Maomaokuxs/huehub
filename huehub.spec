Name:           huehub
Version:        0.1.0
Release:        1%{?dist}
Summary:        Wallpaper color palette extractor for the desktop

License:        GPL-3.0-only
URL:            https://github.com/Maomaokuxs/huehub
Source0:        https://github.com/Maomaokuxs/huehub/archive/refs/tags/v%{version}.tar.gz#/%{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust

%description
huehub extracts a 16-color palette (plus theme colors) from a
wallpaper and prints it as JSON, for the desktop theme sync.
Backends: wallust, hellwal, MD3 (Material Color Utilities 2021
classic) and static hand-drawn palettes, each with per-engine
saturation / hue / brightness tuning.

%prep
%autosetup -n %{name}-%{version} -p1

%build
cargo build --release --locked

%install
mkdir -p %{buildroot}%{_bindir}
install -m 755 target/release/huehub %{buildroot}%{_bindir}/huehub

%files
%license LICENSE
%doc README.md
%{_bindir}/huehub

%changelog
* Tue Dec 08 2026 Maomaokuxs <biyuanh@qq.com> - 0.1.0-1
- Initial package
