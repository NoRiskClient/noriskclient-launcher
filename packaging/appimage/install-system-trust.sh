#!/usr/bin/env bash
set -euo pipefail

source_dir="$(cd "$(dirname "$0")" && pwd)"
appdir="$1"

cc -shared -fPIC -O2 -Wall -Werror -o "$appdir/usr/lib/libnrc-system-trust.so" "$source_dir/system-trust.c" -ldl
cp "$source_dir/system-trust.sh" "$appdir/apprun-hooks/system-trust.sh"
# Match indented exec lines too, so custom AppRun entrypoints get the trust hook.
sed -i '/^[[:space:]]*exec /i source "$this_dir"/apprun-hooks/system-trust.sh' "$appdir/AppRun"
grep -q system-trust.sh "$appdir/AppRun"
