#!/usr/bin/env bash
# Installs the freshly built .deb, starts the app on a virtual screen, and removes it again.
# Meant for a throwaway machine such as a CI runner.
set -euo pipefail
cd "$(dirname "$0")/.."
sudo=$([ "$(id -u)" = 0 ] || echo sudo)
deb=$(ls target/release/bundle/deb/*.deb | head -1)
dpkg-deb -I "$deb" | grep -E 'Package|Version|Depends|Installed-Size'
$sudo apt-get install -y --no-install-recommends "./$deb" >/dev/null
home=$(mktemp -d)
cat > "$home/run.sh" <<'IN'
voxform-desktop & app=$!
for _ in $(seq 40); do xdotool search --onlyvisible --name '^Voxform$' >/dev/null 2>&1 && break; sleep 0.5; done
xdotool search --onlyvisible --name '^Voxform$' >/dev/null || { echo 'The main window did not open.'; exit 1; }
sleep 3
kill -0 $app || { echo 'The app ended by itself.'; exit 1; }
ps -o rss=,time= -p $app | awk '{ printf "Running: %d MB, %s CPU\n", $1 / 1024, $2 }'
voxform-desktop & second=$!
for _ in $(seq 20); do kill -0 $second 2>/dev/null || break; sleep 0.5; done
! kill -0 $second 2>/dev/null || { echo 'A second copy kept running.'; exit 1; }
kill $app
IN
HOME=$home XDG_DATA_HOME=$home/data XDG_CONFIG_HOME=$home/config XDG_RUNTIME_DIR=$(mktemp -d) \
  xvfb-run -a -s '-screen 0 1280x800x24' dbus-run-session bash "$home/run.sh"
package=$(dpkg-deb -f "$deb" Package)
$sudo apt-get remove -y "$package" >/dev/null
! command -v voxform-desktop || { echo 'The program is still there after removal.'; exit 1; }
test -d "$home/data/io.github.v-vendetta21.voxform" # made by the web view at the first start
echo 'Removed. Settings were kept.'
rm -rf "$home"
