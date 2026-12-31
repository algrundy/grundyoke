// Grundyoke live desktop: one sandboxed window over the local Grundyoke runtime.
//
// The window, protocol, and navigation rules follow Vux's desktop shell. The
// renderer has no Node access; it reaches Grundyoke only through the IPC
// operations below, and this process owns the `grundyoke` child.

const { app, BrowserWindow, Menu, clipboard, dialog, ipcMain, net, protocol, shell } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { fileForRequest } = require('./assets.cjs');
const { graphicsMode } = require('./graphics.cjs');
const { GrundyokeRuns, validRunId, configFromEnvironment } = require('./grundyoke.cjs');
const { RemoteGrundyokeRuns } = require('./remote.cjs');

const { validateChange } = require('./thread-change.cjs');
const { validateFilter, validateSelection } = require('./diagnostics-filter.cjs');
const bundleRoot = path.join(__dirname, '..', 'dist');
const appUrl = 'grundyoke://app/';
let mainWindow = null;
let quitting = false;

// Chromium's Vulkan path can leave a blank window on some Linux Wayland
// drivers. As in Vux, Wayland uses software rendering unless
// GRUNDYOKE_LINUX_GRAPHICS=auto or x11 says otherwise.
const graphics = graphicsMode(process.platform, process.env, app.commandLine.getSwitchValue('ozone-platform'));
if (graphics === 'x11') app.commandLine.appendSwitch('ozone-platform', 'x11');
if (graphics === 'software') app.disableHardwareAcceleration();

protocol.registerSchemesAsPrivileged([
  { scheme: 'grundyoke', privileges: { standard: true, secure: true, supportFetchAPI: true } }
]);

const config = configFromEnvironment(process.env);
const publishProgress = (event) => {
  if (mainWindow && !mainWindow.isDestroyed()) mainWindow.webContents.send('grundyoke:progress', event);
};
const runs = config.mode === 'remote'
  ? new RemoteGrundyokeRuns(config, publishProgress)
  : new GrundyokeRuns(config, publishProgress);

/** Whether a URL is part of the bundled app. Node gives every non-special
 * scheme, grundyoke: and file: included, the origin "null", so compare the
 * protocol and host instead of origins. */
function isAppUrl(text) {
  try {
    const url = new URL(text);
    return url.protocol === 'grundyoke:' && url.host === 'app';
  } catch {
    return false;
  }
}

/** Accepts IPC only from this app's own top-level page. */
function fromWindow(event) {
  const frame = event.senderFrame;
  if (!mainWindow || mainWindow.isDestroyed() || event.sender !== mainWindow.webContents ||
      !frame || frame !== event.sender.mainFrame || !isAppUrl(frame.url)) {
    throw new Error('Unknown Grundyoke window');
  }
}

async function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1180,
    height: 820,
    minWidth: 720,
    minHeight: 520,
    title: 'Grundyoke',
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
    if (runs.mode === 'remote') void runs.shutdown();
  });
  await win.loadURL(appUrl);
  // A hidden Wayland window may never paint to trigger ready-to-show.
  if (!win.isDestroyed()) win.show();
}

app.whenReady().then(() => {
  if (!fs.existsSync(path.join(bundleRoot, 'index.html'))) {
    throw new Error('The desktop bundle is missing; run npm run build in ui/desktop');
  }
  protocol.handle('grundyoke', (request) => {
    const file = fileForRequest(bundleRoot, request.url);
    return file ? net.fetch(pathToFileURL(file).toString()) : new Response('Not found', { status: 404 });
  });

  ipcMain.handle('grundyoke:status', (event) => {
    fromWindow(event);
    return runs.status();
  });
  ipcMain.handle('grundyoke:ask', (event, question) => {
    fromWindow(event);
    return runs.ask(question);
  });
  ipcMain.handle('grundyoke:rerun', async (event, id) => {
    fromWindow(event);
    const record = await runs.open(validRunId(id));
    if (!runs.thread || runs.thread !== record.threadId || !record.input || record.status === 'running') {
      throw new Error('Choose a finished prompt with recorded context in this thread');
    }
    return runs.ask(record.objective, record.runId);
  });
  ipcMain.handle('grundyoke:note', (event, id, text, supersedes) => {
    fromWindow(event);
    if (runs.active || threadId(id) !== runs.thread) throw new Error('Select an idle thread');
    if (typeof text !== 'string' || !text.trim() || text.includes('\0') || [...text].length > 1000) throw new Error('Invalid note');
    return runs.note(runs.thread, text, supersedes == null ? null : validRunId(supersedes, 'note'));
  });
  ipcMain.handle('grundyoke:cancel', (event) => {
    fromWindow(event);
    return runs.cancel();
  });
  ipcMain.handle('grundyoke:list-runs', (event, before) => {
    fromWindow(event);
    return runs.listRuns(before);
  });
  ipcMain.handle('grundyoke:open-run', (event, runId) => {
    fromWindow(event);
    return runs.open(runId);
  });
  const threadId = id => validRunId(id, 'thread');
  ipcMain.handle('grundyoke:list-threads', (event, before) => {
    fromWindow(event);
    return runs.listThreads(before == null ? null : threadId(before));
  });
  ipcMain.handle('grundyoke:open-thread', (event, id, offset) => {
    fromWindow(event);
    if (!Number.isSafeInteger(offset) || offset < 0) throw new Error('Invalid run offset');
    return runs.openThread(threadId(id), offset);
  });
  ipcMain.handle('grundyoke:select-thread', (event, id) => {
    fromWindow(event);
    return runs.selectThread(id === null ? null : threadId(id));
  });
  ipcMain.handle('grundyoke:change-thread', (event, id, changes) => {
    fromWindow(event);
    if (runs.active) throw new Error('Wait for the active run to finish');
    if (threadId(id) !== runs.thread) throw new Error('Select the thread before editing');
    return runs.changeThread(runs.thread, validateChange(changes));
  });
  ipcMain.handle('grundyoke:save-thread-view', (event, id, chart, title) => {
    fromWindow(event);
    if (!['status', 'model', 'tool'].includes(chart)) throw new Error('Invalid chart');
    if (title != null && (typeof title !== 'string' || !title.trim() || title.length > 89)) throw new Error('Invalid title');
    return runs.saveThreadView(threadId(id), chart, title);
  });
  ipcMain.handle('grundyoke:list-views', (event, before, thread) => {
    fromWindow(event);
    return runs.listViews(before, thread == null ? null : threadId(thread));
  });
  ipcMain.handle('grundyoke:open-view', (event, viewId) => {
    fromWindow(event);
    return runs.openView(viewId);
  });
  ipcMain.handle('grundyoke:list-imports', (event) => {
    fromWindow(event);
    return runs.listImports();
  });
  ipcMain.handle('grundyoke:decide-import', (event, request, approve) => {
    fromWindow(event);
    if (runs.active) throw new Error('Wait for the active run to finish');
    if (typeof approve !== 'boolean') throw new Error('Invalid decision');
    return runs.decideImport(request, approve);
  });
  ipcMain.handle('grundyoke:diagnostics', (event, filter) => {
    fromWindow(event);
    return runs.diagnostics(validateFilter(filter));
  });
  ipcMain.handle('grundyoke:attempt', (event, id) => {
    fromWindow(event);
    return runs.attempt(validRunId(id, 'attempt'));
  });
  // The operator chooses where a file is written; it can hold source data.
  const saveChosen = async (name, text) => {
    const { canceled, filePath } = await dialog.showSaveDialog(mainWindow, { defaultPath: name });
    if (canceled || !filePath) return null;
    fs.writeFileSync(filePath, text, { mode: 0o600 });
    return filePath;
  };
  ipcMain.handle('grundyoke:export-diagnostics', async (event, filter) => {
    fromWindow(event);
    const clean = validateFilter(filter);
    const { jsonl } = await runs.exportDiagnostics(clean);
    const path = await saveChosen(clean.thread ? `grundyoke-thread-${clean.thread}.jsonl` : 'grundyoke-calls.jsonl', jsonl);
    return path && { path, rows: JSON.parse(jsonl.slice(0, jsonl.indexOf('\n'))).export.rows };
  });
  ipcMain.handle('grundyoke:review', async (event, selection, to) => {
    fromWindow(event);
    const { markdown } = await runs.review(validateSelection(selection));
    if (to === 'clipboard') {
      clipboard.writeText(markdown);
      return { characters: markdown.length };
    }
    const path = await saveChosen('grundyoke-review.md', markdown);
    return path && { path, characters: markdown.length };
  });
  ipcMain.handle('grundyoke:copy', (event, text) => {
    fromWindow(event);
    if (typeof text !== 'string') throw new Error('Only text can be copied');
    clipboard.writeText(text);
  });
  ipcMain.handle('grundyoke:open-link', (event, href) => {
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
  console.error('Could not open Grundyoke:', error);
  app.exit(1);
});

// In local mode, closing the window cancels an active child process first so
// CPM records it as cancelled. In remote mode, run lifetime belongs to the
// server: closing the window releases subscriptions without cancelling.
app.on('before-quit', (event) => {
  if (quitting) return;
  if (runs.mode === 'remote') {
    quitting = true;
    void runs.shutdown();
    return;
  }
  if (!runs.active) return;
  event.preventDefault();
  quitting = true;
  runs.shutdown().finally(() => app.quit());
});
app.on('window-all-closed', () => app.quit());
