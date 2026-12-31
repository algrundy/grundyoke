// The renderer's only route to Grundyoke. Each operation is a fixed IPC call
// that the main process validates; nothing else from Node is exposed.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('grundyoke', {
  status: () => ipcRenderer.invoke('grundyoke:status'),
  ask: (question) => ipcRenderer.invoke('grundyoke:ask', question),
  rerun: id => ipcRenderer.invoke('grundyoke:rerun', id),
  note: (id, text, supersedes) => ipcRenderer.invoke('grundyoke:note', id, text, supersedes),
  cancel: () => ipcRenderer.invoke('grundyoke:cancel'),
  listRuns: (before) => ipcRenderer.invoke('grundyoke:list-runs', before),
  openRun: (runId) => ipcRenderer.invoke('grundyoke:open-run', runId),
  listThreads: (before) => ipcRenderer.invoke('grundyoke:list-threads', before),
  openThread: (id, offset = 0) => ipcRenderer.invoke('grundyoke:open-thread', id, offset),
  selectThread: (id) => ipcRenderer.invoke('grundyoke:select-thread', id),
  changeThread: (id, changes) => ipcRenderer.invoke('grundyoke:change-thread', id, changes),
  saveThreadView: (id, chart, title) => ipcRenderer.invoke('grundyoke:save-thread-view', id, chart, title),
  listViews: (before, thread) => ipcRenderer.invoke('grundyoke:list-views', before, thread),
  openView: (viewId) => ipcRenderer.invoke('grundyoke:open-view', viewId),
  listImports: () => ipcRenderer.invoke('grundyoke:list-imports'),
  decideImport: (request, approve) => ipcRenderer.invoke('grundyoke:decide-import', request, approve),
  diagnostics: (filter) => ipcRenderer.invoke('grundyoke:diagnostics', filter),
  attempt: (id) => ipcRenderer.invoke('grundyoke:attempt', id),
  exportDiagnostics: (filter) => ipcRenderer.invoke('grundyoke:export-diagnostics', filter),
  review: (selection, to) => ipcRenderer.invoke('grundyoke:review', selection, to),
  copy: (text) => ipcRenderer.invoke('grundyoke:copy', text),
  openLink: (href) => ipcRenderer.invoke('grundyoke:open-link', href),
  onProgress: (callback) => {
    const handler = (_event, progress) => callback(progress);
    ipcRenderer.on('grundyoke:progress', handler);
    return () => ipcRenderer.removeListener('grundyoke:progress', handler);
  }
});
