# Runbooks

Operational procedures: how to run, operate, verify, change, and remove each part of Grundyoke.

| Runbook | Covers |
|---|---|
| [Installing Grundyoke](install.md) | First-time setup of the Mac and Smackstation: SSH, `serve`, power policy, wake. |
| [Workflow overview](workflow-overview.md) | A working session: Mac client, Smackstation runtime, receipts. |
| [Live desktop](desktop.md) | The Electron window, local and remote modes. |
| [Remote Wallace execution](remote.md) | `grundyoke serve` over SSH port forwarding. |
| [Components](components/README.md) | One runbook per component or service: FEC INDIV, FEC tables, queries, threads, SEC, capability components, native services (historical), `preference`. |

A runbook states entry points, control flow, state ownership, failure modes, how to change or remove the part (invariant 23), and what has been verified through the user-facing path.
