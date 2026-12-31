#!/bin/sh
# Replay each local rule's capture through Suricata. A rule without a capture,
# a capture that does not raise its rule, and a hit on the clean capture all
# fail.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
config=${SURICATA_CONFIG:-/etc/suricata/suricata.yaml}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

replay() {
    rm -rf "$work/log"
    mkdir "$work/log"
    suricata -c "$config" -S "$here/local.rules" -k none -l "$work/log" -r "$1" \
        --runmode single >"$work/out" 2>&1 || { cat "$work/out" >&2; exit 1; }
}

failed=0
for sid in $(sed -n 's/^[a-z].*sid:\([0-9]*\);.*/\1/p' "$here/local.rules"); do
    capture="$here/captures/sid-$sid.pcap"
    if [ ! -f "$capture" ]; then
        echo "FAIL sid $sid: no capture at $capture"
        failed=1
        continue
    fi
    replay "$capture"
    if grep -q "\"signature_id\":$sid," "$work/log/eve.json"; then
        echo "ok   sid $sid"
    else
        echo "FAIL sid $sid: its capture raised no alert"
        failed=1
    fi
done
replay "$here/captures/clean.pcap"
if grep -q '"event_type":"alert"' "$work/log/eve.json"; then
    echo "FAIL clean capture raised an alert"
    failed=1
else
    echo "ok   clean capture"
fi
exit "$failed"
