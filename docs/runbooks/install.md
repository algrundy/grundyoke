# Installing Grundyoke

The working setup is two machines. The **Mac** runs the desktop. **Smackstation** (`192.168.0.73`, Fedora, RTX 4090) runs Wallace, Ollama and `grundyoke serve`, and holds the state. This page sets up both from scratch. Day-to-day use is in the [desktop runbook](desktop.md) and the [remote runbook](remote.md).

## Mac (desktop client)

Requirements:

- Python 3.9 or newer.
- Node.js 22 or newer, with npm.
- The checkout at `~/grundycraft/grundyoke`.
- Rust is needed only for `--local`.

1. **SSH key.** Authorize the Mac's key for `smackman@192.168.0.73`, then connect once so the host key is in `known_hosts`. The launcher uses `StrictHostKeyChecking=yes` and `BatchMode=yes`, so it never prompts.
   ```bash
   ssh-copy-id smackman@192.168.0.73
   ssh smackman@192.168.0.73 true
   ```
2. **Open the desktop.**
   ```bash
   ./run-grundyoke.py
   ```
   The first run installs the desktop's locked npm dependencies, including Electron's binary, into `ui/desktop/`. Every run rebuilds the renderer, wakes Smackstation if it's asleep, checks that `serve` is answering there, and opens the window through an SSH tunnel. See [desktop](desktop.md#running-it) for `--local`, `--remote` and the other options.
3. **Optional shortcut.** Any script that `exec`s `run-grundyoke.py` will do. The lead's `~/Documents/ChatGPT/grundyoke/run-smackstation.py` is such a shim, so it never needs syncing.

## Smackstation (runtime host)

Requirements:

- Fedora with the NVIDIA driver.
- A Rust toolchain (`~/.cargo/env`).
- Python 3.
- `curl`, `ethtool` and NetworkManager.
- The checkout at `~/grundycraft/grundyoke`. Smackstation has no GitLab credentials, so code arrives from the Mac:
  ```bash
  # On the Mac
  git push smackman@192.168.0.73:grundycraft/grundyoke HEAD:refs/heads/incoming
  # On Smackstation
  cd ~/grundycraft/grundyoke && git reset --hard incoming
  ```

Then, once:

1. **Ollama, 0.40.16 or newer** (`ollama --version`). Older versions cut long prompts without saying so, and Wallace refuses to run against them ([0034](../decisions/0034-gaps-found-dogfooding.md) D4b). It runs as a user unit, `~/.config/systemd/user/ollama.service`, on `127.0.0.1:11434`. Install the models the launcher requests: `qwen3:32b-16k` by default, and any other tag passed to `--model`. Check with `ollama list`. The launcher's `--pull --model TAG` pulls a tag remotely, but `qwen3:32b-16k` is a local tag that has to be created on Smackstation:
   ```bash
   ollama pull qwen3:32b
   printf 'FROM qwen3:32b\nPARAMETER num_ctx 16384\n' > /tmp/qwen3-16k.Modelfile
   ollama create qwen3:32b-16k -f /tmp/qwen3-16k.Modelfile
   ```
   While it is loaded, `ollama ps` should show it entirely on the GPU.
2. **Lingering** (sudo, once). Ollama is a user unit; this starts it at boot with no login session:
   ```bash
   sudo loginctl enable-linger "$USER"
   ```
3. **`grundyoke serve`**, as a system service under its own Linux user ([0046](../decisions/0046-watching-the-box.md) §4). From the Mac, `scripts/push-smackstation.sh` pushes, builds and installs; `sudo` asks for your password on Smackstation. On the box itself:
   ```bash
   cd ~/grundycraft/grundyoke
   DUCKDB_DOWNLOAD_LIB=1 cargo build --locked -p grundyoke
   sudo sh scripts/smackstation/install-serve.sh
   ```
   See [what it installs](#the-service-user). `install-serve.sh` must be run with `sudo` from your own account, not from a root shell.
4. **Server token** (on the Mac, once). The server's token is readable only by its own user, so the Mac keeps a copy at `~/.config/grundyoke/smackstation.token`:
   ```bash
   scripts/fetch-smackstation-token.sh
   ```
5. **Power policy** (optional, sudo). Installs idle suspend after 30 minutes and wired Wake-on-LAN ([0025](../plans/backlog/0023-smackstation-power-policy.md)). It's for a Linux box with systemd that should sleep when idle. Skip it, and step 6, on a host that stays on:
   ```bash
   sudo sh ~/grundycraft/grundyoke/scripts/smackstation/install-power-policy.sh
   ```
6. **Wi-Fi wake** (optional, the fallback to wired wake). The Wi-Fi connection must keep wake-on-WLAN armed for magic packets. Check that this prints `0x8`; if it doesn't, set it with `sudo nmcli connection modify smokecrack 802-11-wireless.wake-on-wlan magic`:
   ```bash
   nmcli -g 802-11-wireless.wake-on-wlan connection show smokecrack
   ```

## The service user

| What | Where | Owner |
|---|---|---|
| Binary and DuckDB library | `/usr/local/libexec/grundyoke/` | root |
| Unit | `/etc/systemd/system/grundyoke-serve.service` | root |
| State and server token | `/var/lib/grundyoke/state/` | `grundyoke`, mode `0700` |
| Component releases | `/var/lib/grundyoke/releases/` | `grundyoke` |
| SEC identity | `/etc/systemd/system/grundyoke-serve.service.d/sec.conf` ([SEC](components/sec.md)) | root |
| Operator commands | `/usr/local/bin/grundyoke-admin` | root |
| Sleep inhibitor rule | `/etc/polkit-1/rules.d/50-grundyoke.rules` | root |

Your account cannot read the state. Use `grundyoke-admin` for CLI commands against it, for example `grundyoke-admin imports` or `grundyoke-admin diagnostics thread 1`.

**What this protects, and what it does not.** Programs running as you can no longer read the server's state or token. They can still change the checkout that gets built, and `sudo` runs the install script from that checkout. Deploy only a checkout you trust.

## Moving a host from the earlier user unit

The first `install-serve.sh` on a host that ran `grundyoke serve` as a user unit does the following:

1. Refuses if a run is active.
2. Stops and disables the user unit and renames its file to `grundyoke-serve.service.replaced`.
3. Copies `~/.local/state/grundyoke/remote-verify` to `/var/lib/grundyoke/state`. The original is not changed.
4. Copies component sources into `/var/lib/grundyoke/releases` and records their new location.
5. Leaves the old token behind, so the server makes a new one. Fetch it on the Mac.
6. Carries over `SEC_USER_AGENT` from the old drop-ins, and points the idle checker at the new token.

The `smackstation` mode switcher on the Mac looks for the user unit, so its `wallace` mode no longer works. Its `--wake-only` still does.

**Going back** (before anything new is recorded that you want to keep):
```bash
sudo systemctl disable --now grundyoke-serve
cd ~/.config/systemd/user && mv grundyoke-serve.service.replaced grundyoke-serve.service
systemctl --user daemon-reload && systemctl --user enable --now grundyoke-serve
```
Then run the Mac launcher from a checkout made before this change. Delete the old state directory once the new service has been verified.

## Updating

From the Mac, commit and run `scripts/push-smackstation.sh [branch]`. It pushes, builds, then asks for your `sudo` password to back up the state to `/var/lib/grundyoke/state.backup-*`, install and restart. Re-run `install-power-policy.sh` only when its script, units or wake settings change. It keeps an existing `/etc/smackstation/idle.conf`.

## Another host or account

Set `SMACKSTATION_USER` and `SMACKSTATION_HOST` for the launcher and the Mac scripts; they default to `smackman` and `192.168.0.73`. The install script takes the account that ran `sudo`. Wake-on-LAN addresses are constants in `scripts/smackstation.py`; use `--no-wake` on another host.

## Checking the install

| Check | Expected |
|---|---|
| `systemctl status grundyoke-serve` (Smackstation) | `active (running)` |
| `ps -o user= -C grundyoke` | `grundyo+` (the `grundyoke` user) |
| `cat /var/lib/grundyoke/state/serve.token` (as yourself) | `Permission denied` |
| During a run, `systemd-inhibit --list` | a `grundyoke serve` block lock on sleep |
| `systemctl list-timers smackstation-idle-suspend.timer` | a next run within a minute |
| `journalctl -u smackstation-idle-suspend -n 3 -o cat` | `idle-suspend: awake …` or `waiting …` lines |
| `sudo ethtool enp3s0 \| grep Wake-on` | `Wake-on: g` |
| `./run-grundyoke.py` (Mac) | the window opens with **Remote runtime ready** |

## Network inspection

Once the server runs as its own user, put Suricata in front of it: [Network inspection on Smackstation](sensor.md).

## Removing it

- On Smackstation:
  - `sudo systemctl disable --now smackstation-idle-suspend.timer`;
  - `sudo systemctl disable --now grundyoke-serve`;
  - delete the files in [the service user](#the-service-user) table, and `/etc/smackstation`.
- `/var/lib/grundyoke` keeps every recorded run until you delete it. Then `sudo userdel grundyoke`.
- On the Mac, delete the checkout. Electron's profile is under the checkout's `.grundyoke/desktop-profile`.
