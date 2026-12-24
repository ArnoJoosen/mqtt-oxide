#!/usr/bin/env bash
# Starts a finished AppImage on a virtual screen and uses it with a real broker:
#   packaging/linux/smoke-test.sh dist/MqttOxide-<version>-x86_64.AppImage
#
# The app gets the files in packaging/smoke-test/, which are in the format of version 0.1.0.
# On failure, dist/smoke-test/ has a picture of the screen and the logs.
# Needs: xvfb xdotool imagemagick mosquitto mosquitto-clients mesa-vulkan-drivers
set -euo pipefail

app=$(realpath "$1")
cd "$(dirname "$0")/../.."
readonly PORT=18830 # As in profiles.json.

work=$(mktemp -d)
app_id='' broker_id='' screen_id=''
failure="FAILED"

finish() {
  local result=$?
  if ((result != 0)); then
    mkdir -p dist/smoke-test
    [[ -z ${DISPLAY:-} ]] || import -window root dist/smoke-test/screen.png || true
    cp "$work"/*.log dist/smoke-test/ || true
    tail -n 15 "$work/app.log" "$work/broker.log" >&2 || true
    echo "$failure" >&2
  fi
  for id in $app_id $broker_id $screen_id; do
    kill "$id" 2>/dev/null || true
  done
  wait 2>/dev/null || true
  rm -rf "$work"
  exit "$result"
}
trap finish EXIT

wait_for() { # what seconds command...
  local what=$1 tries=$(($2 * 5))
  shift 2
  until "$@"; do
    if ((tries-- == 0)); then
      failure="FAILED: $what"
      exit 1
    fi
    sleep 0.2
  done
  echo "ok: $what"
}

# Mosquitto 2 with a login. Its log tells what the app does.
mosquitto_passwd -b -c "$work/passwords" tester test-only
cat > "$work/mosquitto.conf" <<EOF
listener $PORT 127.0.0.1
allow_anonymous false
password_file $work/passwords
log_type all
EOF
start_broker() {
  mosquitto -c "$work/mosquitto.conf" >> "$work/broker.log" 2>&1 &
  broker_id=$!
  wait_for "the broker runs" 10 mosquitto_pub -p "$PORT" -u tester -P test-only \
    --retain -t home/temp -m 21.5
}
logins() { grep -c "New client connected .* as oxide-.*u'tester'" "$work/broker.log" || true; }
deliveries() { grep -c "Sending PUBLISH to oxide-.*'home/temp'" "$work/broker.log" || true; }
logged_in() { (($(logins) >= $1)); }
delivered() { (($(deliveries) >= $1)); }

Xvfb -displayfd 3 -screen 0 1200x800x24 3> "$work/display" 2> "$work/screen.log" &
screen_id=$!
wait_for "the virtual screen runs" 10 test -s "$work/display"
DISPLAY=:$(< "$work/display")
export DISPLAY

start_broker

# Only for the app, so that it cannot touch real settings.
mkdir -p "$work/config/mqttoxide"
cp packaging/smoke-test/*.json "$work/config/mqttoxide/"
env -u WAYLAND_DISPLAY HOME="$work" XDG_CONFIG_HOME="$work/config" APPIMAGE_EXTRACT_AND_RUN=1 \
  "$app" > "$work/app.log" 2>&1 &
app_id=$!

find_window() { window=$(xdotool search --onlyvisible --name '^MQTT Oxide$' | tail -n 1) && [[ -n $window ]]; }
wait_for "the app opens a window" 20 find_window
sleep 1
eval "$(xdotool getwindowgeometry --shell "$window")" # Sets X, Y, WIDTH and HEIGHT.

# The saved connection is in the middle. Tries a few heights, so that a small change of the
# design does not break this.
down=200
click_connection() {
  if ((down < 310)); then
    xdotool mousemove $((X + WIDTH / 2)) $((Y + down)) click 1
    down=$((down + 15))
    sleep 0.3
  fi
  logged_in 1
}
wait_for "the saved connection opens and logs in" 15 click_connection
wait_for "the app gets a message" 10 delivered 1

kill "$broker_id"
wait "$broker_id" 2>/dev/null || true
start_broker
wait_for "the app connects again after a restart of the broker" 20 logged_in 2
wait_for "the app gets a message again" 10 delivered 2

wait_for "the app still runs" 1 kill -0 "$app_id"
echo "The AppImage works."
