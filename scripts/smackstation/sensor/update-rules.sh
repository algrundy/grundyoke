#!/bin/sh
# Fetch Emerging Threats Open and apply Grundyoke's drop list. suricata-update
# tests the result and keeps the previous rules if the test fails.
set -eu
conf=/etc/grundyoke/sensor
rules=/var/lib/suricata/rules/suricata.rules

suricata-update --drop-conf "$conf/drop.conf" --modify-conf "$conf/modify.conf" --no-reload

# A failed download can still leave a small, valid ruleset behind.
drops=$(grep -c '^drop ' "$rules" || true)
if [ "$drops" -lt 100 ]; then
    echo "Only $drops drop rules in $rules; the ruleset did not download or drop.conf matched nothing." >&2
    exit 1
fi
echo "Ruleset ready: $(grep -c '^alert ' "$rules") alert, $drops drop."
