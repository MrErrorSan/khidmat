#!/usr/bin/env bash
# Makes the update.json that installed apps accept: which setup is new, signed. Run by the release workflow.
#   scripts/sign-update.sh <app> <version> <min_os> <setup.exe> <update-keys.txt> <update.json to write>
# Reads the secret key and its password from UPDATE_KEY and UPDATE_KEY_PASSWORD. Needs minisign 2 and python3.
set -euo pipefail
app=$1 version=$2 min_os=$3 setup=$4 trusted=$5 out=$6
: "${UPDATE_KEY:?The secret UPDATE_KEY is missing}" "${UPDATE_KEY_PASSWORD:?The secret UPDATE_KEY_PASSWORD is missing}"
umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

printf '%s\n' "$UPDATE_KEY" | tr -d '\r' > "$work/key"
hash=$(sha256sum < "$setup" | cut -d' ' -f1)
size=$(wc -c < "$setup" | tr -d ' ')
printf '{"format":1,"app":"%s","version":"%s","files":[{"platform":"windows-x64","min_os":%s,"name":"%s","size":%s,"sha256":"%s"}]}' \
  "$app" "$version" "$min_os" "$(basename "$setup")" "$size" "$hash" > "$work/signed.json"
printf '%s\n' "$UPDATE_KEY_PASSWORD" | minisign -S -s "$work/key" -x "$work/sig" -m "$work/signed.json" > /dev/null

# Apps refuse any other key, so never publish with one.
ok=
while read -r key; do
  case $key in ''|'#'*) continue ;; esac
  if minisign -V -q -P "$key" -x "$work/sig" -m "$work/signed.json" 2> /dev/null; then ok=1; fi
done < <(tr -d '\r' < "$trusted"; echo)
[ -n "$ok" ] || { echo "Signed with a key that is not in $trusted: apps would refuse this update." >&2; exit 1; }

python3 - "$work/signed.json" "$work/sig" "$out" <<'PY'
import json, sys
signed, signature = (open(p, encoding="utf-8", newline="").read() for p in sys.argv[1:3])
with open(sys.argv[3], "w", encoding="utf-8", newline="") as f:
    json.dump({"signed": signed, "signature": signature}, f)
PY
echo "Signed $(basename "$setup") $version"
