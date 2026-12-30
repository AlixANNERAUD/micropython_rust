#!/bin/sh
# Move the MicroPython submodule to another release.
# Usage: tools/update-micropython.sh v1.29.0
#
# tools/update-micropython.sh --check
# fails if the submodule is not at the commit of the release that the version of `micropython-sys`
# names, or if the submodule has local changes. It needs the network if the tag is not there.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
path=crates/micropython-sys/micropython
submodule="$root/$path"
manifest="$root/crates/micropython-sys/Cargo.toml"

fail() {
  echo "$1" >&2
  exit 1
}

[ $# -eq 1 ] || fail "usage: $0 <tag> | --check"
[ -e "$submodule/.git" ] || fail "no submodule. Run: git submodule update --init"
[ -z "$(git -C "$submodule" status --porcelain)" ] || fail "the submodule has local changes"

if [ "$1" = "--check" ]; then
  release="$(sed -n 's/^version = ".*+micropython\.\(.*\)"$/\1/p' "$manifest")"
  [ -n "$release" ] || fail "no release in the version of $manifest"
  tag="v$release"
  expected="$(git -C "$submodule" rev-parse --quiet --verify "refs/tags/$tag^{commit}" || true)"
  if [ -z "$expected" ]; then
    # An annotated tag has a second line, with the commit, after the line of the tag.
    remote="$(git -C "$submodule" ls-remote origin "refs/tags/$tag" "refs/tags/$tag^{}")" ||
      fail "cannot read the tags of MicroPython: the tag $tag is not in the submodule, so this check needs the network"
    expected="$(printf '%s\n' "$remote" | tail -n 1 | cut -f 1)"
  fi
  [ -n "$expected" ] || fail "no tag $tag"
  checkout="$(git -C "$submodule" rev-parse HEAD)"
  recorded="$(git -C "$root" ls-files --stage -- "$path" | cut -d ' ' -f 2)"
  [ "$checkout" = "$expected" ] || fail "the submodule is at $checkout, but $tag is $expected"
  [ "$recorded" = "$expected" ] || fail "the repository records $recorded, but $tag is $expected"
  echo "The submodule is at $tag."
else
  tag="$1"
  case "$tag" in
    v*) ;;
    *) fail "a tag starts with v, such as v1.29.0" ;;
  esac
  git -C "$submodule" fetch --quiet --depth 1 --no-tags origin "refs/tags/$tag:refs/tags/$tag"
  git -C "$submodule" -c advice.detachedHead=false checkout --quiet "$tag"
  sed "s/^\(version = \".*+micropython\.\).*\"$/\1${tag#v}\"/" "$manifest" > "$manifest.new"
  mv "$manifest.new" "$manifest"
  # `Cargo.lock` records the version too.
  cargo update --quiet --manifest-path "$root/Cargo.toml" --package micropython-sys
  git -C "$root" add "$path"
  echo "Updated to $tag. Compare interface/mpconfigport.h with the release notes, compare the"
  echo "file list of Cargo.toml with py/, then run: mise run check"
  echo "Before a publication, increase the version number of micropython-sys: crates.io ignores the"
  echo "build metadata after the plus sign, which names the release of MicroPython."
fi
