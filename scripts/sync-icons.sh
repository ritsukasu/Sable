#!/bin/sh
# Refreshes assets/icons from the Lucide package and regenerates the embedded
# table. Run from the repository root after editing scripts/icon-list.txt:
#
#     npm pack lucide-static && tar xzf lucide-static-*.tgz
#     scripts/sync-icons.sh ./package
set -eu

src="${1:?usage: sync-icons.sh <unpacked lucide-static directory>}"
root="$(cd "$(dirname "$0")/.." && pwd)"

while read -r name; do
    [ -n "$name" ] || continue
    cp "$src/icons/$name.svg" "$root/assets/icons/$name.svg"
done < "$root/scripts/icon-list.txt"

cp "$src/LICENSE" "$root/assets/icons/LICENSE-lucide.txt"
python3 "$root/scripts/gen-icon-data.py"
echo "Icons synced. Review assets/icons and apps/sable/src/icon_data.rs."
