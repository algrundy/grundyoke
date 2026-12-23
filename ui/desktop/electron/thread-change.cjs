// Keep the renderer's write surface restricted to the existing ThreadChangeArgs.
function validateChange(change) {
  if (!change || typeof change !== 'object' || Array.isArray(change) || !Object.keys(change).length) {
    throw new Error('Specify a thread change');
  }
  function text(value, limit) {
    if (typeof value !== 'string' || !value.trim() || [...value].length > limit || /\p{Cc}/u.test(value)) {
      throw new Error('Invalid thread title or label');
    }
  }
  for (const [key, value] of Object.entries(change)) {
    if (key === 'budgets') {
      if (!value || Object.keys(value).length !== 3 || !['full', 'reduced', 'notes'].every(k =>
        Number.isInteger(value[k]) && value[k] >= 0 && value[k] <= 65536)) throw new Error('Invalid context budgets');
    } else if (key === 'temperament') {
      if (typeof value !== 'string' || value.includes('\0') || Buffer.byteLength(value) > 8192) throw new Error('Invalid temperament');
    } else if (key === 'model') {
      if (typeof value !== 'string' || !/^(?!-)[!-~]{1,256}$/.test(value)) throw new Error('Invalid model tag');
    } else if (key === 'title') {
      text(value, 200);
    } else if (key === 'add_labels' || key === 'remove_labels') {
      if (!Array.isArray(value) || !value.length || value.length > 32) throw new Error('Change 1 to 32 labels at a time');
      for (const label of value) text(label, 64);
    } else throw new Error('Unknown thread change');
  }
  return change;
}

module.exports = { validateChange };
