#!/usr/bin/env bash
# Writes the Rerun recordings of the demos linked from the README, from MIT licensed logs of the
# corpus (VTO Drone Forensics Program dataset).
#
# The logs are read from the corpus cache: run the corpus test once to download them
# (see crates/dji-log-parser/tests/corpus/README.md). The recordings are published on the `demos`
# branch, and must be written again when the Rerun version changes.
#
# Usage: scripts/demos.sh [output directory, default target/demos]
set -euo pipefail

cd "$(dirname "$0")/.."
logs="${DJI_LOG_CORPUS_DIR:-target/dji-log-corpus}/logs/vto"
out="${1:-target/demos}"
mkdir -p "$out"

cargo build --release -p dji-log-cli

demo() {
    echo "$1: $2"
    ./target/release/dji-log --rrd "$out/$1.rrd" "$logs/$2" > /dev/null
}

# Two batteries and photos
demo inspire2 DF026/DJIFlightRecord_2017-08-29_13-30-41.txt
# Obstacle avoidance and photos
demo phantom4pro DF005/DJIFlightRecord_2017-06-29_11-20-32.txt
# ActiveTrack, virtual sticks, tips and warnings of the app
demo spark DF006/DJIFlightRecord_2017-06-29_13-00-45.txt

ls -l "$out"
