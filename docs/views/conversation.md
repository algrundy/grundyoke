# Conversation and threads

A **thread** is one investigation. Each question in it is a **prompt run** ([0018](../decisions/0018-thread-centric-analytics.md), [threads runbook](../runbooks/components/threads.md)).

- **Conversation**: your prompts and Wallace's answers. An answer is what the model said. The **receipt** is what happened. Check the receipt when they matter.
- **Threads sidebar**: choose or start a thread. **Unthreaded** holds older and operator runs.
- **Edit thread & model**: title, labels, model tag, memory budgets and temperament. Changes affect later prompts only.
- **Thread notepad**: working notes by Wallace or you. Notes are assertions, not evidence.
- **Timeline and counts**: the thread's runs, filterable by status, model or tool. **Save as view** freezes one chart.
- **What Wallace received** (in a receipt): the earlier prompts and notes this run was given. This is context *between* runs. What happens when one run outgrows the model's window is open in [0034](../decisions/0034-gaps-found-dogfooding.md).

Code: `WallacePane.svelte` owns selection and receipts. The other components are listed in [the index](README.md). `threads.js` follows page cursors and groups views.
