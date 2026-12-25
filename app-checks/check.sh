#!/bin/bash
# Drives a real app in a container and prints which steps reached it, as JSON.
#
#   podman build -t localhost/ghosttest3 app-checks
#   app-checks/check.sh wayai|sway gtk3|gtk4|qt6|x11|chromium|chromium-x11|firefox [gpu]
#
# WAYAI is the folder with the wayai binary, built on a system like the image's.
here=$(cd "$(dirname "$0")" && pwd)
binary=${WAYAI:-$here/../target/release}
out=${OUT:-/tmp/app-checks}
mkdir -p "$out"
devices=()
[ "$3" = gpu ] && devices=(--device /dev/dri/renderD128)
timeout 85 podman run --rm --init --network=none --cpus=1.5 --memory=2500m --shm-size=512m "${devices[@]}" \
    -v "$binary":/bin-wayai:ro,z -v "$here/apps":/t:ro,z -v "$out":/out:z localhost/ghosttest3 bash -c '
        export XDG_RUNTIME_DIR=/tmp/xrd LANG=C.UTF-8 NO_AT_BRIDGE=1
        mkdir -m700 $XDG_RUNTIME_DIR /tmp/.X11-unix; chmod 1777 /tmp/.X11-unix
        # Without the file capability that a container may not use.
        cp /usr/bin/sway /usr/local/bin/sway
        cp /t/bwrap /usr/local/bin/bwrap
        exec dbus-run-session -- python3 /t/run.py '"$*" 2>"$out/$1-$2$3.err"
