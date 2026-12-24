#!/bin/sh
# Install Smackstation's power policy (decision 0025). Run on Smackstation:
#   sudo sh ~/grundycraft/grundyoke/scripts/smackstation/install-power-policy.sh
# Re-running updates the script and units; an existing idle.conf is kept.
set -eu
[ "$(id -u)" = 0 ] || { echo "run with sudo" >&2; exit 1; }
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)

install -D -m 0755 "$here/idle-suspend.py" /usr/local/libexec/smackstation-idle-suspend
install -D -m 0644 "$repo/scripts/systemd/smackstation-idle-suspend.service" /etc/systemd/system/smackstation-idle-suspend.service
install -D -m 0644 "$repo/scripts/systemd/smackstation-idle-suspend.timer" /etc/systemd/system/smackstation-idle-suspend.timer
[ -f /etc/smackstation/idle.conf ] || install -D -m 0644 "$here/idle.conf" /etc/smackstation/idle.conf
# The SELinux context must allow systemd to run the script.
command -v restorecon >/dev/null && restorecon -R /usr/local/libexec/smackstation-idle-suspend /etc/smackstation || true
systemctl daemon-reload
systemctl enable --now smackstation-idle-suspend.timer

# Wired Wake-on-LAN: magic packets wake the box through enp3s0.
nmcli connection modify "Wired connection 1" 802-3-ethernet.wake-on-lan magic
nmcli device reapply enp3s0 || nmcli connection up "Wired connection 1"
ethtool enp3s0 | grep -i 'wake-on'

echo
/usr/bin/python3 -I /usr/local/libexec/smackstation-idle-suspend --config /etc/smackstation/idle.conf --dry-run
systemctl list-timers smackstation-idle-suspend.timer --no-pager
