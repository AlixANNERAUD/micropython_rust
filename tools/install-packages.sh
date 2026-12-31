#!/usr/bin/env bash
# Install only the named packages of Ubuntu, for continuous integration. A package server can stop
# without an error, so each attempt has a time limit. The next attempt continues the download.
set -euo pipefail

for _ in 1 2 3 4 5 6; do
  if sudo timeout 60 apt-get update &&
    sudo timeout 180 apt-get install --yes --no-install-recommends "$@"; then
    exit
  fi
  echo "::warning::The installation did not end. Trying again."
done
exit 1
