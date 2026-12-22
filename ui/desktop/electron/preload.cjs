// The renderer's only route to Grundyoke. Each operation is a fixed IPC call
// that the main process validates; nothing else from Node is exposed.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('grundyoke', {
  status: () => ipcRenderer.invoke('grundyoke:status'),
  ask: (question) => ipcRenderer.invoke('grundyoke:ask', question),
  cancel: () => ipcRenderer.invoke('grundyoke:cancel'),
  listRuns: (before) => ipcRenderer.invoke('grundyoke:list-runs', before),
  openRun: (runId) => ipcRenderer.invoke('grundyoke:open-run', runId),
  listViews: (before) => ipcRenderer.invoke('grundyoke:list-views', before),
  openView: (viewId) => ipcRenderer.invoke('grundyoke:open-view', viewId),
  openLink: (href) => ipcRenderer.invoke('grundyoke:open-link', href),
  onProgress: (callback) => {
    const handler = (_event, progress) => callback(progress);
    ipcRenderer.on('grundyoke:progress', handler);
    return () => ipcRenderer.removeListener('grundyoke:progress', handler);
  }
});
