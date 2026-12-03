#!/bin/sh
set -eu

target=${1:?Usage: package-linux.sh <Rust target> <output directory>}
destination=${2:?Usage: package-linux.sh <Rust target> <output directory>}
case "$target" in
    x86_64-unknown-linux-musl) arch=x86_64; deb_arch=amd64 ;;
    aarch64-unknown-linux-musl) arch=aarch64; deb_arch=arm64 ;;
    *) printf 'Unsupported release target: %s\n' "$target" >&2; exit 2 ;;
esac

mkdir -p "$destination"
destination=$(cd "$destination" && pwd)
cd "$(dirname "$0")/.."
version=$(cargo pkgid --locked | sed 's/.*#//')
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}
scratch_dir=$(mktemp -d)
trap 'rm -rf "$scratch_dir"' EXIT
build_dir="$scratch_dir/build"

cargo --config "target.$target.linker='rust-lld'" build --locked --release \
    --target "$target" --target-dir "$build_dir"
binary="$build_dir/$target/release/check"
archive="check-$version-linux-$arch"
tar_root="$scratch_dir/$archive"
deb_root="$scratch_dir/deb"
install -d "$tar_root" "$deb_root/DEBIAN" "$deb_root/usr/bin" "$deb_root/usr/share/doc/check"
install -m 755 "$binary" "$tar_root/check"
install -m 755 "$binary" "$deb_root/usr/bin/check"
install -m 644 LICENSE README.md CHANGELOG.md "$tar_root/"
install -m 644 LICENSE "$deb_root/usr/share/doc/check/copyright"
gzip -n -9 < CHANGELOG.md > "$deb_root/usr/share/doc/check/changelog.gz"
cat > "$deb_root/DEBIAN/control" <<CONTROL
Package: check
Version: $version
Section: utils
Priority: optional
Architecture: $deb_arch
Maintainer: Check project <Pix3lM0on@users.noreply.github.com>
Homepage: https://github.com/Pix3lM0on/check
Description: Grammatically intuitive command-line checking utility
 Check CPU usage and temperature or RAM usage with human-readable or JSON output.
CONTROL
tar --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
    -czf "$destination/$archive.tar.gz" -C "$scratch_dir" "$archive"
dpkg-deb --root-owner-group --build "$deb_root" "$destination/check_${version}_${deb_arch}.deb"
