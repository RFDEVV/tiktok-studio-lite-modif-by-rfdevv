'use strict';

// Only the STService display copy. Never pass these dimensions to SetMixParameter,
// UpdateCanvasLayout, the capture guard, the recording path or a stream encoder.
function displaySize(width, height, compact) {
  const cap = height > width ? 704 : 960;
  if (!compact || Math.max(width, height) <= cap) return [width, height];
  const ratio = cap / Math.max(width, height);
  const even = n => Math.max(2, 2 * Math.round(n * ratio / 2));
  return [even(width), even(height)];
}

function createDisplayScheduler(state, negotiate) {
  let pending;
  return function ensure(width, height) {
    if (!state.mediaSdkReady) return Promise.resolve(false);
    const onAir = state.isStreaming || state.activeStreamId || state.isRecording || state.activeRecordStreamId;
    const sameCanvas = state.displayCanvasWidth === width && state.displayCanvasHeight === height;
    // On scene switches preserve the established size for the entire output session.
    const compact = onAir && sameCanvas && state.stTextureId
      ? state.stTextureWidth !== width || state.stTextureHeight !== height
      : state.compactPreview === true && !state.fullDisplayRequired;
    const [w, h] = displaySize(width, height, compact);
    const canvas = state.activeCanvasId;
    const ready = state.stConnected && state.stTextureId && sameCanvas && state.displayCanvasId === canvas;
    // Never replace a working display on a live/recording canvas just for an editor change.
    if (ready && (onAir || (state.stTextureWidth === w && state.stTextureHeight === h))) {
      return Promise.resolve(true);
    }
    const pid = state.mediaServerPid;
    const key = [pid, canvas, width, height, w, h].join(':');
    if (pending?.key === key) return pending.promise;
    const previous = pending?.promise;
    const entry = { key };
    entry.promise = (async () => {
      if (previous) await previous.catch(() => false);
      if (!state.mediaSdkReady || pid !== state.mediaServerPid) return false;
      const smaller = w !== width || h !== height;
      let ok = await negotiate(w, h).catch(() => false);
      if (!state.mediaSdkReady || pid !== state.mediaServerPid) return false;
      if (!ok && smaller && state.stConnected) {
        // Some adapters only accept a display matching the program dimensions.
        state.fullDisplayRequired = true;
        ok = await negotiate(width, height).catch(() => false);
      }
      if (!ok || !state.mediaSdkReady || pid !== state.mediaServerPid) return false;
      state.displayCanvasId = canvas;
      state.displayCanvasWidth = width;
      state.displayCanvasHeight = height;
      return true;
    })().finally(() => { if (pending === entry) pending = null; });
    pending = entry;
    return entry.promise;
  };
}
module.exports = {displaySize, createDisplayScheduler};
