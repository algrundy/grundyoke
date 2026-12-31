#!/bin/bash
# Put Suricata inline on the grundyoke user's traffic (decision 0046 §5, plan
# 0046 slice 2). Run on Smackstation, in a terminal, after install-serve.sh:
#   ssh -t smackman@192.168.0.73 \
#       'sudo bash ~/grundycraft/grundyoke/scripts/smackstation/sensor/install-sensor.sh'
# Re-running updates the files. Unless you type "keep" at the end, the change
# undoes itself, including when the connection drops.
set -eu

fail() { echo "$*" >&2; exit 1; }
[ "$(uname -s)" = Linux ] || fail "This installs on Smackstation, not here."
[ "$(id -u)" = 0 ] || fail "Run with sudo."
operator=${SUDO_USER:-}
[ -n "$operator" ] && [ "$operator" != root ] || fail "Run through sudo from the operator's account."
[ -t 0 ] || fail "Needs a terminal for the confirmation (ssh -t)."
id grundyoke >/dev/null 2>&1 || fail "No grundyoke user. Run install-serve.sh first."
systemctl is-active --quiet grundyoke-serve.service || fail "grundyoke-serve is not running. Fix that first."

here=$(cd "$(dirname "$0")" && pwd)
conf=/etc/grundyoke/sensor
libexec=/usr/local/libexec/grundyoke
logs=/var/log/suricata/grundyoke
resolv=/run/systemd/resolve/resolv.conf
token=/var/lib/grundyoke/state/serve.token

# The server is restarted below. Refuse while a run is active.
if [ -r "$token" ] &&
    printf 'Authorization: Bearer %s\n' "$(cat "$token")" |
    curl --noproxy '*' -s --max-time 2 -H @- http://127.0.0.1:4810/health |
        grep -q '"busy":true'; then
    fail "A run is active. Try again when it finishes."
fi

[ -r "$resolv" ] || fail "No $resolv; this expects systemd-resolved."
upstream=$(awk '$1 == "nameserver" && $2 !~ /^(127\.|::1$)/ { print $2; exit }' "$resolv")
[ -n "$upstream" ] || fail "No resolver on the network in $resolv."

if ! command -v suricata >/dev/null || ! command -v suricata-update >/dev/null; then
    dnf install -y suricata
fi
command -v suricata-update >/dev/null || fail "suricata-update is missing after installing suricata."
id suricata >/dev/null 2>&1 || fail "The suricata package did not create its user."
if systemctl is-active --quiet suricata.service; then
    fail "The distribution's suricata.service is running. Stop it (or decide how it should coexist) and retry."
fi

install -d -m 0755 /etc/grundyoke "$conf" "$conf/captures" "$libexec"
rm -f "$conf/ids.nft.previous"
[ -f "$conf/ids.nft" ] && cp "$conf/ids.nft" "$conf/ids.nft.previous"
install -m 0644 "$here/ids.nft" "$here/local.rules" "$here/drop.conf" "$here/modify.conf" "$conf/"
install -m 0644 "$here"/captures/*.pcap "$conf/captures/"
install -m 0755 "$here/test-rules.sh" "$conf/test-rules.sh"
install -m 0755 "$here/update-rules.sh" "$libexec/update-rules"
install -m 0755 "$here/rollback.sh" "$libexec/ids-rollback"
install -m 0755 "$here/dns-query.py" "$libexec/dns-query.py"
sed 's/^hosts:.*/hosts: files myhostname dns/' /etc/nsswitch.conf >"$conf/nsswitch.conf"
grep -qx 'hosts: files myhostname dns' "$conf/nsswitch.conf" || fail "Could not write the hosts line."
chmod 0644 "$conf/nsswitch.conf"
for unit in grundyoke-suricata.service grundyoke-ids-rules.service \
    grundyoke-rules-update.service grundyoke-rules-update.timer; do
    install -m 0644 "$here/$unit" "/etc/systemd/system/$unit"
done
install -m 0644 "$here/logrotate.conf" /etc/logrotate.d/grundyoke-suricata
install -d -m 0750 -o suricata -g suricata "$logs"
command -v restorecon >/dev/null && restorecon -R /etc/grundyoke "$libexec" /etc/logrotate.d /var/log/suricata || true
systemctl daemon-reload

echo "Downloading and testing the ruleset (a minute or two)"
"$libexec/update-rules"
"$conf/test-rules.sh"

# From here a failure, a dropped session or silence puts things back.
systemctl stop grundyoke-ids-rollback.timer 2>/dev/null || true
systemctl reset-failed grundyoke-ids-rollback.service 2>/dev/null || true
systemd-run --quiet --on-active=15min --unit=grundyoke-ids-rollback "$libexec/ids-rollback"
kept=
undo() {
    [ -n "$kept" ] && return
    echo "Putting things back." >&2
    "$libexec/ids-rollback" >&2 || true
    systemctl stop grundyoke-ids-rollback.timer 2>/dev/null || true
}
trap undo EXIT
trap 'exit 1' HUP INT TERM

wait_for_suricata() {
    for _ in $(seq 1 180); do
        awk '$1 == 0 { found = 1 } END { exit !found }' /proc/net/netfilter/nfnetlink_queue 2>/dev/null && return 0
        systemctl is-failed --quiet grundyoke-suricata.service && break
        sleep 1
    done
    fail "Suricata did not take the queue: sudo journalctl -u grundyoke-suricata -n 50"
}
query() { runuser -u "$1" -- python3 -I "$libexec/dns-query.py" "$upstream" "$2"; }
# Only records written by this run count.
mark=$(wc -l 2>/dev/null <"$logs/eve.json" || echo 0)
logged() {
    for _ in 1 2 3 4 5 6 7 8; do
        tail -n "+$((mark + 1))" "$logs/eve.json" 2>/dev/null | grep -q -- "$1" && return 0
        sleep 1
    done
    return 1
}

echo "Starting Suricata"
systemctl restart grundyoke-suricata.service
wait_for_suricata
systemctl restart grundyoke-ids-rules.service
install -d -m 0755 /etc/systemd/system/grundyoke-serve.service.d
install -m 0644 "$here/serve-dropin.conf" /etc/systemd/system/grundyoke-serve.service.d/ids.conf
systemctl daemon-reload
systemctl restart grundyoke-serve.service

echo "Checking"
query grundyoke fedoraproject.org || fail "grundyoke cannot reach the resolver through Suricata."
if query grundyoke ids-test.grundyoke.invalid; then
    fail "The test signature did not drop."
fi
logged '"signature_id":1000001' || fail "The drop was not logged."

# The server's own view of name resolution must show up in the records.
systemd-run --quiet --wait --collect --pipe \
    -p User=grundyoke \
    -p BindReadOnlyPaths="$resolv:/etc/resolv.conf" \
    -p BindReadOnlyPaths="$conf/nsswitch.conf:/etc/nsswitch.conf" \
    -p InaccessiblePaths=-/run/systemd/resolve/io.systemd.Resolve \
    getent ahostsv4 data.sec.gov >/dev/null || fail "Name lookup as the server does it failed."
logged '"rrname":"data.sec.gov"' || fail "The server's name lookup is not in the records."

systemctl stop grundyoke-suricata.service
if query grundyoke fedoraproject.org; then
    fail "With Suricata stopped, grundyoke's traffic still flows."
fi
query "$operator" fedoraproject.org || fail "With Suricata stopped, your own traffic stopped too."
systemctl start grundyoke-suricata.service
wait_for_suricata
systemctl is-active --quiet grundyoke-serve.service || fail "grundyoke-serve is not running."

cat <<MESSAGE

All checks passed. One is yours: from a second terminal on the Mac, confirm that
a new SSH connection works:

    ssh $operator@$(hostname -I | awk '{ print $1 }') true && echo ssh works

Then type keep here. Anything else, or no answer in three minutes, undoes this.
MESSAGE
answer=
read -r -t 180 answer || true
[ "$answer" = keep ] || fail "Not confirmed."

systemctl stop grundyoke-ids-rollback.timer
kept=1
systemctl enable --quiet grundyoke-suricata.service grundyoke-ids-rules.service
systemctl enable --quiet --now grundyoke-rules-update.timer
rm -f "$conf/ids.nft.previous"
echo "Kept. Grundyoke's traffic goes through Suricata; records are in $logs."
