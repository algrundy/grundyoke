// Codiak live desktop: one sandboxed window over the local Codiak runtime.
//
// The window, protocol, and navigation rules follow Vux's desktop shell. The
// renderer has no Node access; it reaches Codiak only through the IPC
// operations below, and this process owns the `codiak` child.

const { app, BrowserWindow, Menu, ipcMain, net, protocol, shell } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { fileForRequest } = require('./assets.cjs');
const { graphicsMode } = require('./graphics.cjs');
const { CodiakRuns, configFromEnvironment } = require('./codiak.cjs');

const bundleRoot = path.join(__dirname, '..', 'dist');
const appUrl = 'codiak://app/';
let mainWindow = null;
let quitting = false;

// Chromium's Vulkan path can leave a blank window on some Linux Wayland
// drivers. As in Vux, Wayland uses software rendering unless
// CODIAK_LINUX_GRAPHICS=auto or x11 says otherwise.
const graphics = graphicsMode(process.platform, process.env, app.commandLine.getSwitchValue('ozone-platform'));
if (graphics === 'x11') app.commandLine.appendSwitch('ozone-platform', 'x11');
if (graphics === 'software') app.disableHardwareAcceleration();

protocol.registerSchemesAsPrivileged([
  { scheme: 'codiak', privileges: { standard: true, secure: true, supportFetchAPI: true } }
]);

const runs = new CodiakRuns(configFromEnvironment(process.env), (event) => {
  if (mainWindow && !mainWindow.isDestroyed()) mainWindow.webContents.send('codiak:progress', event);
});

/** Whether a URL is part of the bundled app. Node gives every non-special
 * scheme, codiak: and file: included, the origin "null", so compare the
 * protocol and host instead of origins. */
function isAppUrl(text) {
  try {
    const url = new URL(text);
    return url.protocol === 'codiak:' && url.host === 'app';
  } catch {
    return false;
  }
}

/** Accepts IPC only from this app's own top-level page. */
function fromWindow(event) {
  const frame = event.senderFrame;
  if (!mainWindow || mainWindow.isDestroyed() || event.sender !== mainWindow.webContents ||
      !frame || frame !== event.sender.mainFrame || !isAppUrl(frame.url)) {
    throw new Error('Unknown Codiak window');
  }
}

async function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1180,
    height: 820,
    minWidth: 720,
    minHeight: 520,
    title: 'Codiak',
    backgroundColor: '#0a0f17',
    show: false,
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      nodeIntegration: false,
      contextIsolation: true,
      sandbox: true
    }
  });
  const win = mainWindow;
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.session.setPermissionRequestHandler((_contents, _permission, respond) => respond(false));
  win.webContents.on('will-navigate', (event, destination) => {
    if (!isAppUrl(destination)) event.preventDefault();
  });
  win.on('closed', () => {
    if (mainWindow === win) mainWindow = null;
  });
  await win.loadURL(appUrl);
  // A hidden Wayland window may never paint to trigger ready-to-show.
  if (!win.isDestroyed()) win.show();
}

app.whenReady().then(() => {
  if (!fs.existsSync(path.join(bundleRoot, 'index.html'))) {
    throw new Error('The desktop bundle is missing; run npm run build in ui/desktop');
  }
  protocol.handle('codiak', (request) => {
    const file = fileForRequest(bundleRoot, request.url);
    return file ? net.fetch(pathToFileURL(file).toString()) : new Response('Not found', { status: 404 });
  });

  ipcMain.handle('codiak:status', (event) => {
    fromWindow(event);
    return runs.status();
  });
  ipcMain.handle('codiak:ask', (event, question) => {
    fromWindow(event);
    return runs.ask(question);
  });
  ipcMain.handle('codiak:cancel', (event) => {
    fromWindow(event);
    return runs.cancel();
  });
  ipcMain.handle('codiak:open-run', (event, runId) => {
    fromWindow(event);
    return runs.open(runId);
  });
  ipcMain.handle('codiak:list-views', (event, before) => {
    fromWindow(event);
    return runs.listViews(before);
  });
  ipcMain.handle('codiak:open-view', (event, viewId) => {
    fromWindow(event);
    return runs.openView(viewId);
  });
  ipcMain.handle('codiak:open-link', (event, href) => {
    fromWindow(event);
    if (typeof href !== 'string') throw new Error('Invalid web link');
    const url = new URL(href);
    if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password) {
      throw new Error('Invalid web link');
    }
    return shell.openExternal(url.href);
  });

  Menu.setApplicationMenu(Menu.buildFromTemplate([
    { label: 'File', submenu: [{ role: 'quit' }] },
    { role: 'editMenu' },
    { role: 'viewMenu' },
    { role: 'windowMenu' }
  ]));
  return createWindow();
}).catch((error) => {
  console.error('Could not open Codiak:', error);
  app.exit(1);
});

// Closing the window cancels an active run first, so CPM records it as
// cancelled instead of leaving it running until the next Codiak process.
app.on('before-quit', (event) => {
  if (quitting || !runs.active) return;
  event.preventDefault();
  quitting = true;
  runs.shutdown().finally(() => app.quit());
});
app.on('window-all-closed', () => app.quit());
