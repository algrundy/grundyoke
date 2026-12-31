# Diagnostics

Runs and tool calls, within one thread or across all of them ([plan 0032](../plans/active/0032-run-diagnostics.md)). Open it from **Diagnostics** in the header.

- **Scope and search** narrow by thread, model, date and text. Counts are over the scope, shown beside the total recorded.
- **Tool, then count, then call.** Select a tool for its outcomes, a count for the calls behind it, a call for its arguments, output, policy and error class.
- **Lines** join a call that returned a hash to a later call in the same run that used it.
- **Tokens in / out by turn** is what the model server reported for each of a run's model calls. "In" covers the instructions, tool list, history and results. It is counted after any cutting, so compare it with the model's window (a `-8k` tag holds 8,192): a count pinned near a ceiling, or one that falls from one turn to the next, is a reason to look for `truncating input prompt` in `journalctl --user -u ollama`. Every reply is counted, including one holding a refused tool call. A reply that ended for another reason, such as the output limit, says so. Runs recorded before this have no counts.
- **Unsourced** means a value was in no earlier result, prompt, context or artifact registry. It is something to check, not proof of invention.
- **Save review** writes Markdown for a person or an assistant to read. **Export** writes JSON Lines. Both can hold source data and prompts.

Known limits: only whole 64-character hashes are traced, so IDs such as revision or result numbers draw no line. A registry match means an artifact exists, not that the run saw it. Each report rereads every attempt.

Code: `DiagnosticsView.svelte`, `LineageLines.svelte`, `diagnostics.js`, and `crates/cpm/src/diagnostics*.rs`. CLI forms are in the [desktop runbook](../runbooks/desktop.md#diagnostics).
