# Grundyoke workflow overview

Use the MacBook to ask Wallace questions and inspect evidence. Smackstation (`192.168.0.73`, Fedora, RTX 4090) runs Wallace and Ollama. CPM owns the run history and receipts in SQLite, and Smackstation keeps the DuckDB datasets and retained artifacts.

| Where | What you do there |
| --- | --- |
| MacBook | Open the SSH tunnel, launch Electron, submit objectives, follow progress, and reopen runs. |
| Smackstation | Build and run `grundyoke serve` in `tmux`, run Ollama, inspect local state, and register capabilities. |

## Start a session

1. SSH to Smackstation as `smackman`. Build from the Grundyoke checkout, confirm the selected model is available in Ollama, and start the server in the `grundyoke-serve` tmux session using the runbook. Use the same server `--state` path each time you want to reopen the same history. The runbook uses `~/.local/state/grundyoke/remote-verify` for the test workspace. [Fedora launch commands](remote.md#1-launch-grundyoke-serve-on-smackstation-fedora)
2. On the Mac, copy that state directory's bearer token to the private file in the runbook, then leave the tunnel running in its own terminal tab. [SSH and token setup](remote.md#2-open-the-ssh-tunnel-and-copy-the-token-on-the-mac)
3. From the Mac checkout, open the desktop in remote mode:

   ```sh
   ./run-grundyoke.py --remote http://127.0.0.1:4810 \
     --token-file ~/.config/grundyoke/smackstation.token
   ```

## Run and inspect an investigation

1. Start with a bounded question. For a new workspace, ask Wallace to call `dataset_catalog` and report the retained datasets. For an existing dataset, name the revision and ask for its coverage and the exact result.
2. Note the run ID. The Activity pane and **Server runs** lead back to the persisted answer, tool attempts, and evidence references. A second client can inspect the same run while it works. Smackstation admits one recorded run at a time.
3. Close Electron whenever you need to leave. Reopen it to follow the active run or select its completed result from **Server runs**. Use **Cancel** when you want Wallace to stop. A clean cancellation records `cancelled`. Recovery records `interrupted` for an unfinished run whose worker was stopped before it could write its outcome.
4. When a receipt names a retained artifact, retrieve it through the authenticated API by digest. The HTTP route accepts artifacts up to 64 MiB. For larger files, use `grundyoke --state PATH artifact get DIGEST > FILE` on Smackstation. [Terminal inspection commands](remote.md#4-second-client-observation-from-a-terminal)

## Stop or update Smackstation

Send Ctrl+C to the server's tmux pane to stop admission and let the active run finish. A second signal or the configured drain deadline requests cancellation. The server keeps its API up while CPM settles the run. If the run is still busy and health reports `recovery_error`, clear the blocking SQLite transaction or let the other CLI writer release `writer.lock`. Check the tmux log for a clean exit before starting another server on the same state directory.

For a routine update, wait for the current investigation to finish before stopping the server. Rebuild from the intended checkout, relaunch with the same state path, and reconnect the Mac. After a forced stop, startup recovery marks unfinished runs `interrupted` and preserves committed receipts.

## Where to make changes

| Area | Owner |
| --- | --- |
| Admission, cancellation, recovery, and receipts | CPM |
| HTTP API and supervised Wallace worker | `grundyoke serve` |
| Capability discovery and calls | CMCP and the existing runtime |
| Capability packaging and signing | `grundyctl`, followed by operator registration with `grundyoke register` |
| Conversation, progress, and inspection | Electron on the Mac |

[Remote execution decision](../decisions/0014-remote-wallace-execution.md) · [Capability contract decision](../decisions/0012-capability-contract-in-grundyoke.md)
