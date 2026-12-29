// The export filter the renderer may send: CPM's DiagnosticsFilter fields only.
function validateFilter(filter) {
  const clean = {};
  for (const [key, value] of Object.entries(filter ?? {})) {
    if (value === undefined || value === null || value === '') continue;
    if (key === 'run' && Number.isSafeInteger(value) && value > 0) clean.run = value;
    // A refused call keeps the name a model sent, so tool names are any printable text.
    else if (key === 'tool' && typeof value === 'string' && /^[^\p{Cc}]{1,200}$/u.test(value)) clean.tool = value;
    else if (['status', 'outcome', 'class'].includes(key) && typeof value === 'string' && /^[\w.-]{1,100}$/.test(value)) clean[key] = value;
    else throw new Error(`Invalid export filter: ${key}`);
  }
  return clean;
}

module.exports = { validateFilter };
