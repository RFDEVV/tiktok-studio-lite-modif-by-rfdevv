'use strict';

// Provenance: TikTok LIVE Studio 1.41.2
// - resources/app/static/js/async/8504.a255e9e0.js
//   (diagnosis_config_v2, LivePerfAndNetAutoAdaptService, /webcast/room/ping/anchor/ clientTimeDiff)

const CPU_USAGE_LIMIT = 0.90;
const MEMORY_USAGE_LIMIT = 0.85;
const GPU_3D_USAGE_LIMIT = 0.85;
const RENDER_NO_STUTTER_LIMIT = 0.90;
const ENCODE_NO_STUTTER_LIMIT = 0.90;
const PUSH_NO_STUTTER_LIMIT = 0.90;

/**
 * Computes server-to-client clock offset (ms) using midpoint RTT from /webcast/room/ping/anchor/.
 * @param {number} reqStartMs
 * @param {number} respEndMs
 * @param {number} serverNowMs
 * @returns {number}
 */
function computeClientTimeDiffMs(reqStartMs, respEndMs, serverNowMs) {
  if (!Number.isFinite(reqStartMs) || !Number.isFinite(respEndMs) || !Number.isFinite(serverNowMs)) {
    return 0;
  }
  const midpoint = reqStartMs + (respEndMs - reqStartMs) / 2;
  return Math.round(serverNowMs - midpoint);
}

function gearLadder(shortSide, fps) {
  if (shortSide >= 1080 && fps > 30) return 3; // 1080p60
  if (shortSide >= 1080) return 2;             // 1080p30
  if (shortSide >= 720 && fps > 30) return 1;  // 720p60
  if (shortSide >= 720) return 0;              // 720p30
  return -1;                                   // 480p30
}

function gearSpec(gearIndex) {
  if (gearIndex >= 3) return { shortSide: 1080, longSide: 1920, fps: 60, bitrateKbps: 6000 };
  if (gearIndex === 2) return { shortSide: 1080, longSide: 1920, fps: 30, bitrateKbps: 4500 };
  if (gearIndex === 1) return { shortSide: 720, longSide: 1280, fps: 60, bitrateKbps: 4000 };
  if (gearIndex === 0) return { shortSide: 720, longSide: 1280, fps: 30, bitrateKbps: 2500 };
  return { shortSide: 480, longSide: 854, fps: 30, bitrateKbps: 1200 };
}

/**
 * Evaluates system performance & network stutter against diagnosis_config_v2 and returns
 * Starship ReconfigVideoOutput + abrStrategy JSON decision.
 * @param {string} metricsJson
 * @returns {string}
 */
function evaluateAutoAdaptJson(metricsJson) {
  let m;
  try {
    m = JSON.parse(metricsJson);
  } catch {
    return '';
  }
  if (!m || typeof m !== 'object') {
    return '';
  }

  const cpu = typeof m.cpuUsage === 'number' && Number.isFinite(m.cpuUsage) ? m.cpuUsage : 0;
  const mem = typeof m.memoryUsage === 'number' && Number.isFinite(m.memoryUsage) ? m.memoryUsage : 0;
  const gpu = typeof m.gpu3dUsage === 'number' && Number.isFinite(m.gpu3dUsage) ? m.gpu3dUsage : 0;
  const renderOk =
    typeof m.renderNoStutterRatio === 'number' && Number.isFinite(m.renderNoStutterRatio)
      ? m.renderNoStutterRatio
      : 1;
  const encodeOk =
    typeof m.encodeNoStutterRatio === 'number' && Number.isFinite(m.encodeNoStutterRatio)
      ? m.encodeNoStutterRatio
      : 1;
  const pushOk =
    typeof m.pushNoStutterRatio === 'number' && Number.isFinite(m.pushNoStutterRatio)
      ? m.pushNoStutterRatio
      : 1;

  const isPortrait = Boolean(m.isPortrait);
  const rawW = typeof m.currentWidth === 'number' && Number.isFinite(m.currentWidth) ? Math.trunc(m.currentWidth) : 0;
  const rawH = typeof m.currentHeight === 'number' && Number.isFinite(m.currentHeight) ? Math.trunc(m.currentHeight) : 1080;
  const shortSide = rawW > 0 ? Math.min(rawW, rawH) : rawH;
  const currentFps = typeof m.currentFps === 'number' && Number.isFinite(m.currentFps) ? Math.trunc(m.currentFps) : 60;
  const currentBitrate =
    typeof m.currentBitrateKbps === 'number' && Number.isFinite(m.currentBitrateKbps) && m.currentBitrateKbps > 0
      ? Math.round(m.currentBitrateKbps)
      : 6000;

  const perfOverload =
    cpu >= CPU_USAGE_LIMIT ||
    mem >= MEMORY_USAGE_LIMIT ||
    gpu >= GPU_3D_USAGE_LIMIT ||
    renderOk < RENDER_NO_STUTTER_LIMIT ||
    encodeOk < ENCODE_NO_STUTTER_LIMIT;
  const netOverload = pushOk < PUSH_NO_STUTTER_LIMIT;

  const curGear = gearLadder(shortSide, currentFps);

  if (!perfOverload && !netOverload) {
    const minBr = Math.round(Math.max(currentBitrate / 2, 500));
    const curSpec = gearSpec(curGear);
    const w = isPortrait ? curSpec.shortSide : curSpec.longSide;
    const h = isPortrait ? curSpec.longSide : curSpec.shortSide;
    return JSON.stringify({
      action: 'hold',
      reason: 'none',
      width: w,
      height: h,
      fps: currentFps,
      bitrateKbps: currentBitrate,
      minBitrateKbps: minBr,
      abrStrategy: JSON.stringify({ up: currentBitrate, down: minBr }),
    });
  }

  // Step down 2 gears when moving from 1080p60 under overload (matching 1080p60 -> 720p30 fast relief), else 1 gear
  const nextGear = curGear >= 3 ? 0 : Math.max(-1, curGear - 1);
  const nextSpec = gearSpec(nextGear);
  const nextWidth = isPortrait ? nextSpec.shortSide : nextSpec.longSide;
  const nextHeight = isPortrait ? nextSpec.longSide : nextSpec.shortSide;
  const minBitrateKbps = Math.round(Math.max(nextSpec.bitrateKbps / 2, 500));
  const reason = perfOverload ? 'perf' : 'net';

  return JSON.stringify({
    action: 'downgrade',
    reason: reason,
    width: nextWidth,
    height: nextHeight,
    fps: nextSpec.fps,
    bitrateKbps: nextSpec.bitrateKbps,
    minBitrateKbps: minBitrateKbps,
    abrStrategy: JSON.stringify({ up: nextSpec.bitrateKbps, down: minBitrateKbps }),
  });
}

module.exports = {
  computeClientTimeDiffMs,
  evaluateAutoAdaptJson,
};
