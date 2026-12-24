#!/usr/bin/env bash
# Runs the live audio tests on a private PulseAudio server, so that your own audio is untouched.
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(mktemp -d)
export XDG_RUNTIME_DIR="$dir" PULSE_SERVER="unix:$dir/pulse/native"
chmod 700 "$dir"
pulseaudio -n --daemonize=no --exit-idle-time=-1 --log-level=error -L module-native-protocol-unix &
server=$!
trap 'kill $server 2>/dev/null || true; wait $server 2>/dev/null || true; rm -rf "$dir"' EXIT
for _ in $(seq 50); do pactl info >/dev/null 2>&1 && break; sleep 0.1; done
cargo test -p voxform-audio --test pulse -- --ignored --nocapture
cargo test -p voxform-app --test live -- --ignored --nocapture
