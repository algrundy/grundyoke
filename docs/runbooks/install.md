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
   The first run installs the desktop's locked npm dependencies, including Electron's binary, into `ui/desktop/`. Every run rebuilds the renderer, wakes Smackstation if it's asleep, starts `serve` there if it isn't answering, and opens the window through an SSH tunnel. See [desktop](desktop.md#running-it) for `--local`, `--remote` and the other options.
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
2. **Lingering** (sudo, once). This lets user units run with no login session and start at boot:
   ```bash
   sudo loginctl enable-linger smackman
   ```
3. **`grundyoke serve`** (no sudo). Builds Grundyoke and installs the user unit, `scripts/systemd/grundyoke-serve.service`, with state `~/.local/state/grundyoke/remote-verify` on `127.0.0.1:4810` ([0024](../plans/backlog/0023-smackstation-power-policy.md)):
   ```bash
   sh ~/grundycraft/grundyoke/scripts/smackstation/install-serve.sh
   ```
4. **Power policy** (optional, sudo). Installs idle suspend after 30 minutes and wired Wake-on-LAN ([0025](../plans/backlog/0023-smackstation-power-policy.md)). It's for a Linux box with systemd that should sleep when idle. Skip it, and step 5, on a host that stays on:
   ```bash
   sudo sh ~/grundycraft/grundyoke/scripts/smackstation/install-power-policy.sh
   ```
5. **Wi-Fi wake** (optional, the fallback to wired wake). The Wi-Fi connection must keep wake-on-WLAN armed for magic packets. Check that this prints `0x8`; if it doesn't, set it with `sudo nmcli connection modify smokecrack 802-11-wireless.wake-on-wlan magic`:
   ```bash
   nmcli -g 802-11-wireless.wake-on-wlan connection show smokecrack
   ```

## Updating

After pushing to `incoming` and resetting the checkout, re-run `install-serve.sh`. It rebuilds and restarts `serve`, which lets an active run finish first. Re-run `install-power-policy.sh` only when its script, units or wake settings change. It keeps an existing `/etc/smackstation/idle.conf`.

## Checking the install

| Check | Expected |
|---|---|
| `systemctl --user status grundyoke-serve` (Smackstation) | `active (running)` |
| `systemctl list-timers smackstation-idle-suspend.timer` | a next run within a minute |
| `journalctl -u smackstation-idle-suspend -n 3 -o cat` | `idle-suspend: awake …` or `waiting …` lines |
| `sudo ethtool enp3s0 \| grep Wake-on` | `Wake-on: g` |
| `./run-grundyoke.py` (Mac) | the window opens with **Remote runtime ready** |

## Removing it

- On Smackstation:
  - `sudo systemctl disable --now smackstation-idle-suspend.timer`;
  - `systemctl --user disable --now grundyoke-serve`;
  - delete the unit files and `/etc/smackstation`.
- The state directory keeps every recorded run until you delete it.
- On the Mac, delete the checkout. Electron's profile is under the checkout's `.grundyoke/desktop-profile`.
