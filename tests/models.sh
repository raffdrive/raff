#!/usr/bin/env bash
# Fetches the models for the search by meaning and for reading scans (200 MB, once) to where a Raff
# that you build here finds them. The Dockerfile fetches the same files.
set -euo pipefail
cd "$(dirname "$0")/.."

grep -oP '^(FROM scratch AS \K\S+|ADD --chmod=444 --checksum=sha256:\K\S+ https://huggingface\.co\S+ \S+)' Dockerfile |
  while read -r sum from to; do
    if [ -z "$from" ]; then
      folder=server/target/share/raff/$sum
      mkdir -p "$folder"
      continue
    fi
    to=$folder$to
    [ -e "$to" ] && continue
    curl --fail --silent --show-error --location --output "$to.new" "$from"
    echo "$sum  $to.new" | sha256sum --check --quiet
    mv "$to.new" "$to"
  done
