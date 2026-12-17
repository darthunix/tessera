#!/bin/sh
# apt-get update on a runner of GitHub, without the runner's sources of
# Microsoft's packages: no job installs from them, and their server has
# refused the runners now and then (403), which failed the update, the
# step and the job before it built anything.
#   apt-update.sh
set -eu

for list in /etc/apt/sources.list.d/*; do
    if grep -q packages.microsoft.com "$list" 2>/dev/null; then
        sudo rm -f "$list"
    fi
done
sudo apt-get update -qq
