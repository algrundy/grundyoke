#!/bin/sh
# Undo an install-sensor.sh run that was not confirmed. With an earlier install
# to return to, its queue rules are restored; otherwise inspection is removed
# and the server runs as it did before.
set -u
conf=/etc/grundyoke/sensor
dropin=/etc/systemd/system/grundyoke-serve.service.d/ids.conf

if [ -f "$conf/ids.nft.previous" ]; then
    mv "$conf/ids.nft.previous" "$conf/ids.nft"
    systemctl restart grundyoke-suricata.service
    nft -f "$conf/ids.nft"
    echo "Restored the previous queue rules."
else
    # The server stops requiring the queue rules before they are stopped.
    rm -f "$dropin"
    systemctl daemon-reload
    systemctl disable --now grundyoke-ids-rules.service grundyoke-suricata.service grundyoke-rules-update.timer
    nft delete table inet grundyoke_ids 2>/dev/null
    systemctl restart grundyoke-serve.service
    echo "Removed inspection. Grundyoke's traffic is not being checked."
fi
