# Network inspection on Smackstation

Suricata sits inline on everything the `grundyoke` user sends off the box ([ADR 0046](../decisions/0046-watching-the-box.md) §5). Other users' traffic, including your SSH, is not touched.

## Before you start

- The [service user](install.md#the-service-user) is installed and `grundyoke-serve` is running.
- Smackstation resolves names with `systemd-resolved` (Fedora's default).
- You can open a second SSH session to check the box is still reachable.
- Expect a few hundred MB more memory in use once the published rules are loaded.

## Install

Push the branch, then run the installer in a terminal:

```bash
scripts/push-smackstation.sh
ssh -t smackman@192.168.0.73 \
  'sudo bash ~/grundycraft/grundyoke/scripts/smackstation/sensor/install-sensor.sh'
```

It installs `suricata` with `dnf`, downloads Emerging Threats Open, replays the local rules' captures, puts Suricata inline and restarts `grundyoke-serve`. It then checks that:

1. a lookup from `grundyoke` gets through;
2. the test signature drops and is logged;
3. a lookup made the way the server makes it appears in the records;
4. with Suricata stopped, `grundyoke` is cut off and your account is not.

Last, it asks you to confirm from a second terminal that SSH works, and to type `keep`. Any failure, a lost connection or no answer puts things back.

## What is installed

| Path | What it is |
|---|---|
| `/etc/grundyoke/sensor/` | Queue rules, local signatures and their captures, drop list, the server's `nsswitch.conf` |
| `grundyoke-suricata.service` | Suricata on NFQUEUE 0, as the `suricata` user |
| `grundyoke-ids-rules.service` | Loads the `nftables` table `inet grundyoke_ids`; `grundyoke-serve` requires it |
| `grundyoke-rules-update.timer` | Daily ruleset update |
| `/etc/systemd/system/grundyoke-serve.service.d/ids.conf` | Makes the server ask the network's resolver directly |
| `/var/log/suricata/grundyoke/` | Records (`eve.json`): alerts, flows, DNS, TLS, HTTP, anomalies. Kept 13 weeks |

## Rules

Published rules alert, except malware, command and control and known-bad addresses, which drop (`drop.conf`). The daily update refuses a result with fewer than 100 drop rules, which means the download failed.

To add a signature of your own:

1. Add it to `scripts/smackstation/sensor/local.rules` with the next ID after 1000001.
2. Add a capture that should raise it to `make-captures.py` and run that script.
3. Run `scripts/smackstation/sensor/test-rules.sh` (needs `suricata` installed).
4. Commit, push and run the installer again.

A change to any file in `sensor/` reaches the box only through the installer. A normal deploy leaves the sensor as it is.

## Reading the records

On Smackstation:

```bash
sudo grep '"event_type":"alert"' /var/log/suricata/grundyoke/eve.json | tail
sudo grep '"event_type":"dns"' /var/log/suricata/grundyoke/eve.json | tail
```

A dropped connection shows `"action":"blocked"`. A hit does not stop the run yet; that is plan 0046 slice 3.

## When runs cannot reach the network

This is what a stopped Suricata looks like, by design.

```bash
systemctl status grundyoke-suricata grundyoke-ids-rules
sudo journalctl -u grundyoke-suricata -n 50
sudo ausearch -m avc -ts recent      # SELinux refusals
```

If the box has moved to another network or its resolver changed, restart `grundyoke-serve`. If something flushed `nftables`, traffic flows uninspected until `sudo systemctl reload grundyoke-ids-rules`.

## Turning it off

```bash
sudo /usr/local/libexec/grundyoke/ids-rollback
```

The server then runs uninspected. The records, rules and the `suricata` package stay.

## What it does not cover

- Traffic on the loopback interface, such as Ollama.
- The content of TLS connections. Rules see names, addresses and handshakes.
- A lookup a program asks `systemd-resolved` for over D-Bus, which does not leave as that user.
- Anything done by someone with root on the box.
