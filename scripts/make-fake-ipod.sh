#!/usr/bin/env bash
# Builds a throw-away fake iPod folder for trying PodSync without a real device, and prints its path.
#
#   scripts/make-fake-ipod.sh [folder] [--without id,id]
#
# The folder gets iPod_Control/, Reprise/Extensions/ with empty .rvx placeholders and an empty
# Music/. Without a folder a new temporary one is made. --without leaves some extensions out; the
# ids are folder-sync, codec, flac, opus, vorbis, wavpack and hires-wav.
#
# Point PodSync at it with "Choose iPod..." on the Device screen. It never touches a real device.
set -euo pipefail

ALL=(folder-sync codec flac opus vorbis wavpack hires-wav)
dir=""
without=""
while [ $# -gt 0 ]; do
  case "$1" in
    --without)
      [ $# -ge 2 ] || { echo "--without needs a list of ids, for example: --without hires-wav,opus" >&2; exit 2; }
      without="$2"; shift 2 ;;
    --without=*) without="${1#--without=}"; shift ;;
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "Unknown option: $1" >&2; exit 2 ;;
    *) [ -z "$dir" ] || { echo "Only one folder can be given." >&2; exit 2; }; dir="$1"; shift ;;
  esac
done

skip=()
if [ -n "$without" ]; then
  IFS=',' read -r -a skip <<< "$without"
fi
for id in ${skip[@]+"${skip[@]}"}; do
  [ -z "$id" ] && continue
  ok=0
  for known in "${ALL[@]}"; do [ "$known" = "$id" ] && ok=1; done
  [ "$ok" = 1 ] || { echo "Unknown extension id: $id. Valid ids: ${ALL[*]}" >&2; exit 2; }
done

if [ -z "$dir" ]; then
  dir="$(mktemp -d "${TMPDIR:-/tmp}/podsync-fake-ipod.XXXXXX")/IPOD"
fi
if [ -e "$dir" ] && [ -n "$(ls -A "$dir" 2>/dev/null)" ]; then
  echo "$dir is not empty; choose an empty or new folder." >&2
  exit 1
fi

mkdir -p "$dir/iPod_Control/Device" "$dir/iPod_Control/iTunes" "$dir/Reprise/Extensions" "$dir/Music"
for id in "${ALL[@]}"; do
  skipit=0
  for s in ${skip[@]+"${skip[@]}"}; do [ "$s" = "$id" ] && skipit=1; done
  [ "$skipit" = 1 ] || : > "$dir/Reprise/Extensions/$id.rvx"
done
printf '%s\n' "$dir"
