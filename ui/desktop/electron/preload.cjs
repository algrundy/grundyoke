// The renderer's only route to Codiak. Each operation is a fixed IPC call
// that the main process validates; nothing else from Node is exposed.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('codiak', {
  status: () => ipcRenderer.invoke('codiak:status'),
  ask: (question) => ipcRenderer.invoke('codiak:ask', question),
  cancel: () => ipcRenderer.invoke('codiak:cancel'),
  openRun: (runId) => ipcRenderer.invoke('codiak:open-run', runId),
  listViews: (before) => ipcRenderer.invoke('codiak:list-views', before),
  openView: (viewId) => ipcRenderer.invoke('codiak:open-view', viewId),
  openLink: (href) => ipcRenderer.invoke('codiak:open-link', href),
  onProgress: (callback) => {
    const handler = (_event, progress) => callback(progress);
    ipcRenderer.on('codiak:progress', handler);
    return () => ipcRenderer.removeListener('codiak:progress', handler);
  }
});
