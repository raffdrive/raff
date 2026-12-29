#!/usr/bin/env bash
# Fetches the model for the search by meaning (160 MB, once) to where a Raff that you build here finds
# it. The Dockerfile fetches the same two files.
set -euo pipefail
cd "$(dirname "$0")/.."

folder=server/target/share/raff/meaning
mkdir -p "$folder"
grep -oP '^ADD --chmod=444 --checksum=sha256:\K\S+ https://huggingface\.co\S+ \S+' Dockerfile |
  while read -r sum from to; do
    to=$folder/$(basename "$to")
    [ -e "$to" ] && continue
    curl --fail --silent --show-error --location --output "$to.new" "$from"
    echo "$sum  $to.new" | sha256sum --check --quiet
    mv "$to.new" "$to"
  done
