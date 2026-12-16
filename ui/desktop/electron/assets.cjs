// Resolves grundyoke://app/ requests to files in the built bundle only
// (adapted from Vux's desktop/assets.cjs). A path outside the bundle or a
// missing asset is refused instead of receiving HTML as JavaScript.
const fs = require('node:fs');
const path = require('node:path');

function fileForRequest(bundleRoot, requestUrl) {
  let url;
  try {
    url = new URL(requestUrl);
  } catch {
    return null;
  }
  if (url.protocol !== 'grundyoke:' || url.hostname !== 'app') return null;

  let requested;
  try {
    requested = decodeURIComponent(url.pathname).replace(/^\/+/, '');
  } catch {
    return null;
  }
  const root = path.resolve(bundleRoot);
  const target = path.resolve(root, requested || 'index.html');
  const relative = path.relative(root, target);
  if (relative === '..' || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative)) {
    return null;
  }
  try {
    if (fs.statSync(target).isFile()) return target;
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  return path.extname(requested) ? null : path.join(root, 'index.html');
}

module.exports = { fileForRequest };
