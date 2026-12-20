#!/usr/bin/env bash
# Makes the two source archives that the spec file needs:
#   image-updater-<version>.tar.gz         the source (same layout as a GitHub tag archive)
#   image-updater-<version>-vendor.tar.xz  all Rust crates (cargo vendor)
#
# Usage: packaging/make-sources.sh [output-dir]
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$(mkdir -p "${1:-$root}" && cd "${1:-$root}" && pwd)"
name=image-updater
version="$(rpmspec -q --qf '%{version}\n' --srpm "$root/packaging/$name.spec" 2>/dev/null \
           || sed -n 's/^Version:[[:space:]]*//p' "$root/packaging/$name.spec")"
prefix="$name-$version"

cd "$root"

# Make sure that Cargo.toml and the spec file agree.
cargo_version="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
if [[ "$cargo_version" != "$version" ]]; then
    echo "Version mismatch: spec has $version, Cargo.toml has $cargo_version" >&2
    exit 1
fi

# 1. Source archive.
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    git archive --format=tar.gz --prefix="$prefix/" -o "$out/$prefix.tar.gz" HEAD
else
    tar --exclude=./target --exclude=./vendor --exclude=./.git --exclude='*.tar.*' \
        --exclude='*.rpm' --transform "s|^\.|$prefix|" -czf "$out/$prefix.tar.gz" .
fi

# 2. Vendored crates. cargo-rpm-macros expects a directory named "vendor".
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cargo vendor --quiet --locked --versioned-dirs "$tmp/vendor" >/dev/null
tar -C "$tmp" -cJf "$out/$prefix-vendor.tar.xz" vendor

echo "Wrote $out/$prefix.tar.gz"
echo "Wrote $out/$prefix-vendor.tar.xz"
