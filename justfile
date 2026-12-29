prefix := env("PREFIX", "/usr")
destdir := env("DESTDIR", "")
root := quote(destdir + prefix)

[doc("Check the format and the lints")]
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings

[doc("Run all tests")]
test:
    cargo test --workspace --locked --no-fail-fast

[doc("Build the release binary")]
build:
    cargo build --workspace --release --locked

[doc("Build the Arch package and install it with pacman")]
install: package
    cd target/package && sudo pacman -U $(makepkg --packagelist)

[doc("Remove the installed Arch package")]
uninstall:
    sudo pacman -R zestshell

[doc("Copy the built files without a package, for other distributions")]
install-files:
    pkg/stage.sh {{ root }}

[doc("Remove the files of install-files")]
uninstall-files:
    cd {{ root }}/bin && rm -f zestshell zestshell-settings zestshell-system zestwall zsctl
    rm -f {{ root }}/share/applications/zestshell-settings.desktop
    cd {{ root }}/share/zestshell/settings && rm -f lock.toml shell.toml system.toml wallpaper.toml zestterm.toml
    cd {{ root }}/share/dbus-1/services && rm -f org.zest.System.service org.zest.Term.service org.zest.Wallpaper.service
    rm -f {{ root }}/lib/udev/rules.d/70-zestshell.rules
    rm -rf {{ root }}/share/doc/zestshell

[doc("Build the Arch package from the files in this folder into target/package")]
package:
    pkg/arch/build-local.sh

[doc("Build the packages for every distribution in containers: target/packages")]
packages:
    pkg/build-all.sh

[doc("Release a version. GitHub builds the packages: just release [--alpha | --beta] [VERSION] [--dry-run]")]
release *args:
    @pkg/release.sh {{ args }}

[doc("Upload the released version to the Ubuntu PPA: just ppa [--rev N] [--no-upload] [--dry-run]")]
ppa *args:
    @pkg/deb/release-ppa.sh {{ args }}

[doc("Push the released version to the AUR. just release does it for stable versions once the package is there: just aur [--build] [--no-push]")]
aur *args:
    @pkg/arch/release-aur.sh {{ args }}
