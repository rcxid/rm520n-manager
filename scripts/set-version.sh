#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 1 ]; then
	echo "usage: $0 <x.y.z>" >&2
	exit 1
fi

VER="$1"
if ! [[ "$VER" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
	echo "error: version must match x.y.z (got: $VER)" >&2
	exit 1
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

echo "$VER" > "$ROOT/VERSION"
sed -i.bak -E "s/^version = \"[0-9]+\.[0-9]+\.[0-9]+\"/version = \"$VER\"/" "$ROOT/rm520nctl/Cargo.toml"
sed -i.bak -E "s/^PKG_VERSION:=[0-9]+\.[0-9]+\.[0-9]+/PKG_VERSION:=$VER/" \
	"$ROOT/rm520nctl/Makefile" \
	"$ROOT/luci-app-rm520n/Makefile" \
	"$ROOT/luci-i18n-rm520n-zh-cn/Makefile"
rm -f "$ROOT/rm520nctl/Cargo.toml.bak" \
	"$ROOT/rm520nctl/Makefile.bak" \
	"$ROOT/luci-app-rm520n/Makefile.bak" \
	"$ROOT/luci-i18n-rm520n-zh-cn/Makefile.bak"

echo "Updated unified version to $VER"
