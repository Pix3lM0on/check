#!/bin/sh
set -eu

assets=${1:?Usage: verify-linux-packages.sh <asset directory> <version> <architecture> [emulator]}
version=${2:?Missing version}
arch=${3:?Missing architecture}
shift 3
case "$arch" in
    x86_64) deb_arch=amd64; machine='Advanced Micro Devices X86-64' ;;
    aarch64) deb_arch=arm64; machine='AArch64' ;;
    *) printf 'Unsupported release architecture: %s\n' "$arch" >&2; exit 2 ;;
esac
export LC_ALL=C

scratch_dir=$(mktemp -d)
trap 'rm -rf "$scratch_dir"' EXIT
archive="check-$version-linux-$arch"
package="$assets/check_${version}_${deb_arch}.deb"

test "$(dpkg-deb -f "$package" Package)" = check
test "$(dpkg-deb -f "$package" Version)" = "$version"
test "$(dpkg-deb -f "$package" Architecture)" = "$deb_arch"

tar -xzf "$assets/$archive.tar.gz" -C "$scratch_dir"
dpkg-deb -x "$package" "$scratch_dir/deb"
binary="$scratch_dir/$archive/check"
installed="$scratch_dir/deb/usr/bin/check"
test -x "$binary"
test -x "$installed"
cmp "$binary" "$installed"
readelf -h "$binary" | grep -F "$machine"
if readelf -l "$binary" | grep -q INTERP; then
    printf 'Release binaries must not require a dynamic interpreter\n' >&2
    exit 1
fi

python3 "$(dirname "$0")/smoke-linux.py" "$version" "$@" "$binary"
python3 "$(dirname "$0")/smoke-linux.py" "$version" "$@" "$installed"
