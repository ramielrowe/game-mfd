#!/bin/bash
# Takes the app through a session, with panels, screens and a game that aren't there, and
# makes pictures on the way. It is for comparing two versions of the app. It never talks
# to the real game or to UEX, and reads none of your key files.
#
#   cargo build --release --features rehearsal --bin game-mfd --example mock_game
#   cargo build --release --no-default-features --features winit,lua,rehearsal --bin game-mfd-next
#   tools/session.sh <session> <new folder> <program> [<folder to compare with>]
#
# For example, to compare the program without Bevy with the other one, in folders outside the
# project:
#
#   tools/session.sh tools/session.txt /tmp/bevy target/release/game-mfd
#   tools/session.sh tools/session.txt /tmp/next target/release/game-mfd-next /tmp/bevy
#
# `tools/session-one.txt` does it with one MFD. `tools/session-trade.txt` has the lists with
# prices, swaps and more holds. In `tools/session-screens.txt` the screens go, move and come
# back.
#
# The session is a file as in `src/winwing/rehearsal.rs`. The lines for this script begin
# with `#`:
#
#   # screens <number of MFDs>
#   # prices, for a session with the made-up prices of the mock game
#   # shot <seconds> <name>
#
# The designs are those in the program. With `GAME_MFD_LUA=$PWD/scripts` they are the
# files in that folder, and with `GAME_MFD_LUA=off` the pages in Rust.
#
# The new folder gets the pictures, what the game was told (game.txt), how the app ended and
# which design it keeps (end.txt), and the logs. With a folder to compare with, the script
# counts the pixels that differ, compares the first two files, and fails if anything is
# different.
#
# It needs Linux, Xvfb, xdotool, setxkbmap, ImageMagick, and Vulkan in software for the
# version on Bevy (the package mesa-vulkan-drivers).
set -eu
export LC_ALL=C

if [ $# -lt 3 ]; then
    echo "session.sh <session> <new folder> <program> [<folder to compare with>]" >&2
    exit 2
fi
repo=$(dirname "$(dirname "$(realpath "$0")")")
session=$(realpath "$1")
program=$(realpath "$3")
before=${4:+$(realpath "$4")}
mock=${MOCK_GAME:-$repo/target/release/examples/mock_game}
mkdir "$2"
out=$(realpath "$2")

# The app looks for its files in the folder where it starts and in the one above. This
# passphrase is the one of the mock. Older versions have it in a file of its own.
place=$(mktemp -d)
mkdir "$place/run"
echo rehearsal > "$place/run/sc_passphrase.txt"
echo '{"version": 1, "star_citizen": {"telemetry_passphrase": "rehearsal"}}' > "$place/settings.json"

pids=()
finish() {
    for pid in "${pids[@]}"; do kill "$pid" 2> /dev/null || true; done
    wait 2> /dev/null || true
    rm -r "$place"
}
trap finish EXIT
fail() {
    echo "$1" >&2
    exit 1
}
# until_true <seconds> <command...>
until_true() {
    local end=$((SECONDS + $1))
    shift
    until "$@"; do
        [ $SECONDS -lt $end ] || return 1
        sleep 0.05
    done
}

screens=$(awk '$1 == "#" && $2 == "screens" { print $3 }' "$session")
screens=${screens:-1}

"$mock" > "$out/game.txt" 2> "$out/game.log" &
pids+=($!)
until_true 5 grep -qs "The mock game is at" "$out/game.log" || fail "no mock game: $(cat "$out/game.log")"

Xvfb -displayfd 1 -screen 0 "$((768 * screens))x1024x24" > "$place/display" 2> /dev/null &
pids+=($!)
until_true 10 test -s "$place/display" || fail "no Xvfb"
DISPLAY=:$(cat "$place/display")
export DISPLAY
unset WAYLAND_DISPLAY

# Bevy's way over OpenGL doesn't work on Xvfb.
export WGPU_BACKEND=vulkan VK_DRIVER_FILES=${VK_DRIVER_FILES:-/usr/share/vulkan/icd.d/lvp_icd.json}
export GAME_MFD_PANELS=$session GAME_MFD_SCREENS=$screens NO_COLOR=1
export GAME_MFD_SETTINGS=$place/settings.json
if grep -qx "# prices" "$session"; then export GAME_MFD_PRICES=http://127.0.0.1:2943; fi
(cd "$place/run" && exec "$program") > "$out/app.log" 2>&1 &
app=$!
pids+=("$app")
until_true 20 grep -q "Rehearsal with" "$out/app.log" || fail "no rehearsal in $out/app.log"
start=$EPOCHREALTIME

# With Bevy, the windows wait for something to happen on the screen. A new keyboard will do.
windows() { [ "$(xdotool search --onlyvisible --name '^MFD[0-9]' 2> /dev/null | wc -l)" = "$screens" ]; }
wake() {
    windows && return
    for keyboard in us de us; do
        setxkbmap "$keyboard"
        sleep 0.2
    done
    windows
}
until_true 10 wake || fail "not every window is there"

while read -r at name; do
    sleep "$(awk "BEGIN { left = $start + $at - $EPOCHREALTIME; print (left > 0 ? left : 0) }")"
    kill -0 "$app" 2> /dev/null || fail "the app ended before $name"
    import -window root "$out/$name.png"
done < <(awk '$1 == "#" && $2 == "shot" { print $3, $4 }' "$session")

# A session can end with EXIT.
ended() { ! kill -0 "$app" 2> /dev/null; }
if until_true 5 ended; then
    code=0
    wait "$app" || code=$?
    echo "the app ended with $code" > "$out/end.txt"
else
    echo "the app went on" > "$out/end.txt"
fi

# The app keeps the design for the next time.
if [ -e "$place/run/design.txt" ]; then
    echo "it keeps the design $(cat "$place/run/design.txt")" >> "$out/end.txt"
fi

[ -n "$before" ] || exit 0
same=true
for picture in "$out"/*.png "$before"/*.png; do
    name=$(basename "$picture")
    pixels=$(compare -metric AE "$before/$name" "$out/$name" null: 2>&1 || true)
    # Newer versions add the share in brackets.
    if [ "${pixels%% *}" != 0 ]; then
        echo "$name: $pixels"
        same=false
    fi
done
for file in game.txt end.txt; do
    diff "$before/$file" "$out/$file" || same=false
done
$same || fail "The session went differently."
echo "The session went the same way."
