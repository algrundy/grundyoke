/** Elapsed time as m:ss, or h:mm:ss after an hour. */
export function elapsed(milliseconds) {
  const total = Math.max(0, Math.floor(milliseconds / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = String(total % 60).padStart(2, '0');
  return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${seconds}` : `${minutes}:${seconds}`;
}

/** CPM timestamps are UTC without a zone: "2026-12-12 18:45:08". */
export function recordedTime(text) {
  if (!text) return '';
  const date = new Date(`${text.replace(' ', 'T')}Z`);
  return Number.isNaN(date.getTime()) ? text : date.toLocaleString();
}

export const OUTCOME_LABELS = {
  completed: 'completed',
  failed: 'failed',
  cancelled: 'cancelled',
  interrupted: 'interrupted',
  stopped: 'stopped without a recorded outcome',
  running: 'running'
};
