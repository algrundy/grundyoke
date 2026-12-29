// The diagnostics arguments the renderer may send: CPM's DiagnosticsFilter and
// DiagnosticsSelection fields only.
const PRINTABLE = {
  // A refused call keeps the name a model sent, so tool names are any printable text.
  tool: /^[^\p{Cc}]{1,200}$/u,
  model: /^[^\p{Cc}]{1,200}$/u,
  search: /^[^\p{Cc}]{1,500}$/u,
  status: /^[\w.-]{1,100}$/,
  outcome: /^[\w.-]{1,100}$/,
  class: /^[\w.-]{1,100}$/,
  since: /^\d{4}-\d{2}-\d{2}( \d{2}:\d{2}:\d{2})?$/,
  before: /^\d{4}-\d{2}-\d{2}( \d{2}:\d{2}:\d{2})?$/
};
const positive = (value) => Number.isSafeInteger(value) && value > 0;

function validateFilter(filter) {
  const clean = {};
  for (const [key, value] of Object.entries(filter ?? {})) {
    if (value === undefined || value === null || value === '') continue;
    if ((key === 'run' || key === 'thread') && positive(value)) clean[key] = value;
    else if (key === 'unsourced' && typeof value === 'boolean') clean[key] = value;
    else if (Object.hasOwn(PRINTABLE, key) && typeof value === 'string' && PRINTABLE[key].test(value)) clean[key] = value;
    else throw new Error(`Invalid diagnostics filter: ${key}`);
  }
  return clean;
}

function validateSelection(selection) {
  const { attempts = [], run = null, ...rest } = selection ?? {};
  if (Object.keys(rest).length || !Array.isArray(attempts) || attempts.length > 5000
    || !attempts.every(positive) || (run !== null && !positive(run)) || (!attempts.length && run === null)) {
    throw new Error('Invalid review selection');
  }
  return run === null ? { attempts } : { attempts, run };
}

module.exports = { validateFilter, validateSelection };
