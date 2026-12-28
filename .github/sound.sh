#!/bin/sh
# The equaliser hears what Linux plays: once with PulseAudio and once with PipeWire. A tone goes to an output that
# leads nowhere, and the app has to see it.
set -eu
program=$(cargo test --locked --no-run --message-format=json 2>/dev/null | jq -r 'select(.executable != null) | .executable' | tail -1)
export XDG_RUNTIME_DIR="${RUNNER_TEMP:-/tmp}/sound"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
python3 - > tone.raw <<'TONE'
import math, struct, sys
sys.stdout.buffer.write(b"".join(struct.pack("<h", int(9000 * math.sin(i * 440 * math.tau / 48000))) for i in range(48000 * 8)))
TONE
sudo apt-get update -q > /dev/null

case "$1" in
pulse)
    sudo apt-get install -yq pulseaudio pulseaudio-utils > /dev/null
    pulseaudio --start --exit-idle-time=-1
    pactl load-module module-null-sink sink_name=nowhere
    pactl set-default-sink nowhere
    pacat --format=s16le --rate=48000 --channels=1 tone.raw &
    sleep 1
    "$program" sound::linux::the_computer_can_be_heard --ignored --nocapture
    ;;
pipewire)
    # No PulseAudio here, not even its programs, so the app has to take the other way.
    sudo apt-get install -yq pipewire pipewire-bin wireplumber dbus > /dev/null
    export program
    dbus-run-session -- sh -eu -c '
        pipewire & sleep 1
        wireplumber & sleep 2
        pw-cli create-node adapter "{ factory.name=support.null-audio-sink node.name=nowhere media.class=Audio/Sink object.linger=true audio.position=[FL FR] }"
        sleep 1
        pw-cat --version
        pw-cat --help | grep -i raw || echo "pw-cat has no --raw"
        pw-play --raw --format s16 --rate 48000 --channels 1 tone.raw & sleep 1
        "$program" sound::linux::pipewire_can_be_heard --ignored --nocapture
    '
    ;;
esac
