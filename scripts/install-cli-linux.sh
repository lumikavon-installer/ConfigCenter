#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
  echo "Usage: sudo sh scripts/install-cli-linux.sh /path/to/config-center-cli" >&2
  exit 2
fi
if [ "$(id -u)" -ne 0 ]; then
  echo "Administrator rights are required to install /usr/local/bin/config-center-cli." >&2
  exit 1
fi
if [ ! -f "$1" ] || [ ! -x "$1" ]; then
  echo "The source must be an executable config-center-cli binary." >&2
  exit 1
fi
if [ -e /usr/local/bin/config-center-cli ] || [ -L /usr/local/bin/config-center-cli ]; then
  echo "/usr/local/bin/config-center-cli already exists; remove it through its package or installer first." >&2
  exit 1
fi
install -d -m 0755 /usr/local/bin
install -m 0755 -- "$1" /usr/local/bin/config-center-cli
echo "Installed /usr/local/bin/config-center-cli"
