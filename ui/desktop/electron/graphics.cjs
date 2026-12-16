// Chooses Electron's Linux graphics mode (from Vux's desktop/graphics.cjs).
// Wayland defaults to software rendering; GRUNDYOKE_LINUX_GRAPHICS=auto keeps
// native GPU rendering and x11 uses XWayland.
function graphicsMode(platform, env, ozonePlatform = '') {
  if (platform !== 'linux') return 'native';
  if (env.XDG_SESSION_TYPE !== 'wayland' && !env.WAYLAND_DISPLAY) return 'native';
  if (ozonePlatform === 'x11') return 'native';
  const preference = env.GRUNDYOKE_LINUX_GRAPHICS || 'software';
  if (preference === 'x11' && env.DISPLAY) return 'x11';
  if (preference === 'auto') return 'native';
  return 'software';
}

module.exports = { graphicsMode };
