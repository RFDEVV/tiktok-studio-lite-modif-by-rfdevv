'use strict';

// Provenance: TikTok LIVE Studio 1.41.2
// - resources/app/static/js/async/8504.a255e9e0.js (speedtest_bandwidth_level, speed_test_bandwidth_reservation)

const LEVEL_1_MAX_BPS = 2977955.84;
const LEVEL_2_MAX_BPS = 5599395.84;

const DUAL_RESERVE_T1_BPS = 6300654.592;
const DUAL_RESERVE_T2_BPS = 14002429.952;
const DUAL_RESERVE_T3_BPS = 15869420.544;

/**
 * Classifies upload probe bandwidth (bps) into TikTok LIVE Studio 1.41.2 tier 1, 2, or 3.
 * @param {number} uploadBps
 * @returns {number}
 */
function classifyBandwidthLevel(uploadBps) {
  if (!Number.isFinite(uploadBps) || uploadBps < LEVEL_1_MAX_BPS) {
    return 1;
  }
  if (uploadBps < LEVEL_2_MAX_BPS) {
    return 2;
  }
  return 3;
}

/**
 * Returns the dual-canvas bandwidth reservation factor from TikTok LIVE Studio 1.41.2 config.
 * @param {number} uploadBps
 * @returns {number}
 */
function computeDualReservationFactor(uploadBps) {
  if (!Number.isFinite(uploadBps) || uploadBps < DUAL_RESERVE_T1_BPS) {
    return 0;
  }
  if (uploadBps < DUAL_RESERVE_T2_BPS) {
    return 0.05;
  }
  if (uploadBps < DUAL_RESERVE_T3_BPS) {
    return 0.15;
  }
  return 0.25;
}

/**
 * Computes recommended resolution, FPS, target bitrate, and ABR floor from upload probe speed.
 * @param {number} uploadBps
 * @param {boolean} isDualCanvas
 * @param {boolean} isPortrait
 * @returns {string}
 */
function recommendStreamProfileJson(uploadBps, isDualCanvas, isPortrait) {
  const safeBps = Number.isFinite(uploadBps) && uploadBps > 0 ? uploadBps : 0;
  const level = classifyBandwidthLevel(safeBps);
  const reservationFactor = isDualCanvas ? computeDualReservationFactor(safeBps) : 0;
  const usableBps = safeBps * (1 - reservationFactor);
  const usableKbps = usableBps / 1000;

  let shortSide = 720;
  let longSide = 1280;
  let fps = 30;
  let bitrateKbps = 2500;

  if (level === 1) {
    shortSide = 720;
    longSide = 1280;
    fps = 30;
    const raw = Math.round(usableKbps * 0.75);
    bitrateKbps = Math.max(800, Math.min(2500, raw > 0 ? raw : 1500));
  } else if (level === 2) {
    shortSide = 720;
    longSide = 1280;
    fps = 60;
    const raw = Math.round(usableKbps * 0.75);
    bitrateKbps = Math.max(2500, Math.min(4500, raw));
  } else {
    shortSide = 1080;
    longSide = 1920;
    fps = 60;
    const raw = Math.round(usableKbps * 0.75);
    bitrateKbps = Math.max(4500, Math.min(8000, raw));
  }

  const minBitrateKbps = Math.round(Math.max(bitrateKbps / 2, 500));
  const width = isPortrait ? shortSide : longSide;
  const height = isPortrait ? longSide : shortSide;

  return JSON.stringify({
    level: level,
    reservationFactor: reservationFactor,
    width: width,
    height: height,
    fps: fps,
    bitrateKbps: bitrateKbps,
    minBitrateKbps: minBitrateKbps,
  });
}

module.exports = {
  classifyBandwidthLevel,
  computeDualReservationFactor,
  recommendStreamProfileJson,
};
