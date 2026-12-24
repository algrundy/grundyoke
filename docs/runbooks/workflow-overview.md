# Grundyoke workflow overview

Use the MacBook to ask Wallace questions and inspect evidence. Smackstation (`192.168.0.73`, Fedora, RTX 4090) runs Wallace and Ollama. CPM owns the run history and receipts in SQLite, and Smackstation keeps the DuckDB datasets and retained artifacts.

| Where | What you do there |
| --- | --- |
| MacBook | Launch the desktop, submit objectives, follow progress, and reopen runs. |
| Smackstation | Runs `grundyoke serve` (a systemd user unit) and Ollama, sleeps when idle, and wakes on demand. Inspect local state and register capabilities here. |

## Start a session

On the Mac, from the checkout:

```sh
./run-grundyoke.py
```

The launcher wakes Smackstation if needed, starts `serve` there if it isn't answering, and tunnels to it. A request from an open window wakes a sleeping box. First-time setup for both machines is in [install](install.md). Doing it by hand with a manual tunnel is still possible: see [remote](remote.md#2-open-the-ssh-tunnel-and-copy-the-token-on-the-mac).

## Run and inspect an investigation

1. Start with a bounded question. For a new workspace, ask Wallace to call `dataset_catalog` and report the retained datasets. For an existing dataset, name the revision and ask for its coverage and the exact result.
2. Note the run ID. The Activity pane and **Server runs** lead back to the persisted answer, tool attempts, and evidence references. A second client can inspect the same run while it works. Smackstation admits one recorded run at a time.
3. Close Electron whenever you need to leave. Reopen it to follow the active run or select its completed result from **Server runs**. Use **Cancel** when you want Wallace to stop. A clean cancellation records `cancelled`. Recovery records `interrupted` for an unfinished run whose worker was stopped before it could write its outcome.
4. When a receipt names a retained artifact, retrieve it through the authenticated API by digest. The HTTP route accepts artifacts up to 64 MiB. For larger files, use `grundyoke --state PATH artifact get DIGEST > FILE` on Smackstation. [Terminal inspection commands](remote.md#4-second-client-observation-from-a-terminal)

## Stop or update Smackstation

`systemctl --user stop grundyoke-serve` stops admission and lets the active run finish. The unit's stop timeout covers the drain and cancellation. If the run is still busy and health reports `recovery_error`, clear the blocking SQLite transaction or let the other CLI writer release `writer.lock`. Logs: `journalctl --user -u grundyoke-serve`.

For a routine update, push to `incoming`, reset the checkout, and re-run `scripts/smackstation/install-serve.sh`. It rebuilds and restarts `serve`, draining first. After a forced stop, startup recovery marks unfinished runs `interrupted` and preserves committed receipts.

## Where to make changes

| Area | Owner |
| --- | --- |
| Admission, cancellation, recovery, and receipts | CPM |
| HTTP API and supervised Wallace worker | `grundyoke serve` |
| Capability discovery and calls | CMCP and the existing runtime |
| Capability packaging and signing | `grundyctl`, followed by operator registration with `grundyoke register` |
| Conversation, progress, and inspection | Electron on the Mac |

[Remote execution decision](../decisions/0014-remote-wallace-execution.md) · [Capability contract decision](../decisions/0012-capability-contract-in-grundyoke.md)
