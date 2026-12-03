#!/bin/sh
set -eu

assets=${1:?Usage: package-arch.sh <asset directory> <version>}
version=${2:?Missing version}
assets=$(cd "$assets" && pwd)
cd "$(dirname "$0")/.."
archive="check-$version-linux-x86_64.tar.gz"
digest=$(sha256sum "$assets/$archive" | cut -d ' ' -f1)
input=$(mktemp -d)
trap 'rm -rf "$input"' EXIT
cp packaging/arch/PKGBUILD "$assets/$archive" "$input/"
chmod a+rX "$input" "$input/PKGBUILD" "$input/$archive"
tar -cf - -C "$input" PKGBUILD "$archive" | docker run --rm -i \
    -e CHECK_RELEASE_VERSION="$version" -e CHECK_SOURCE_SHA256="$digest" \
    --mount "type=bind,source=$assets,target=/output" \
    archlinux:base-devel /bin/bash -euc '
        useradd --create-home builder
        mkdir /home/builder/package
        tar -xf - -C /home/builder/package
        chown -R builder:builder /home/builder/package
        cd /home/builder/package
        runuser -u builder --preserve-environment -- makepkg --noconfirm
        package="check-cli-$CHECK_RELEASE_VERSION-1-x86_64.pkg.tar.zst"
        pacman -U --noconfirm "$package" >&2
        test "$(pacman -Q check-cli)" = "check-cli $CHECK_RELEASE_VERSION-1"
        test "$(check version)" = "check $CHECK_RELEASE_VERSION"
        check --json ram usage
        install -m 644 "$package" "/output/$package"
    '
package="$assets/check-cli-$version-1-x86_64.pkg.tar.zst"
tar --zstd -xf "$package" -C "$input" usr/bin/check
tar -xzf "$assets/$archive" -C "$input" "check-$version-linux-x86_64/check"
cmp "$input/usr/bin/check" "$input/check-$version-linux-x86_64/check"
python3 scripts/smoke-linux.py "$version" "$input/usr/bin/check"
