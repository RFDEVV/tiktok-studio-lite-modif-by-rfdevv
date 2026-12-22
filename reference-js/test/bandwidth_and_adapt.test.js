'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const {
  classifyBandwidthLevel,
  computeDualReservationFactor,
  recommendStreamProfileJson,
} = require('../src/bandwidth_probe.js');
const {
  computeClientTimeDiffMs,
  evaluateAutoAdaptJson,
} = require('../src/auto_adapt.js');

test('classifyBandwidthLevel matches exact TikTok LIVE Studio 1.41.2 thresholds', () => {
  assert.equal(classifyBandwidthLevel(-500), 1);
  assert.equal(classifyBandwidthLevel(0), 1);
  assert.equal(classifyBandwidthLevel(2977955.83), 1);
  assert.equal(classifyBandwidthLevel(2977955.84), 2);
  assert.equal(classifyBandwidthLevel(5599395.83), 2);
  assert.equal(classifyBandwidthLevel(5599395.84), 3);
  assert.equal(classifyBandwidthLevel(0xb00000), 3);
  assert.equal(classifyBandwidthLevel(25000000), 3);
});

test('computeDualReservationFactor matches 1.41.2 dual reservation brackets', () => {
  assert.equal(computeDualReservationFactor(0), 0);
  assert.equal(computeDualReservationFactor(5000000), 0);
  assert.equal(computeDualReservationFactor(6300654.6), 0.05);
  assert.equal(computeDualReservationFactor(14500000), 0.15);
  assert.equal(computeDualReservationFactor(16000000), 0.25);
});

test('recommendStreamProfileJson computes single and dual canvas profile with 500 kbps floor', () => {
  const low = JSON.parse(recommendStreamProfileJson(1200000, false, false));
  assert.equal(low.level, 1);
  assert.equal(low.width, 1280);
  assert.equal(low.height, 720);
  assert.equal(low.fps, 30);
  assert.equal(low.minBitrateKbps, 500);

  const highPortrait = JSON.parse(recommendStreamProfileJson(10000000, false, true));
  assert.equal(highPortrait.level, 3);
  assert.equal(highPortrait.width, 1080);
  assert.equal(highPortrait.height, 1920);
  assert.equal(highPortrait.fps, 60);
  assert.ok(highPortrait.bitrateKbps >= 6000);

  const highDual = JSON.parse(recommendStreamProfileJson(16000000, true, false));
  assert.equal(highDual.reservationFactor, 0.25);
});

test('computeClientTimeDiffMs computes RTT-compensated server clock offset for /webcast/room/ping/anchor/', () => {
  // reqStart = 1000, respEnd = 1200 (midpoint = 1100), serverNow = 1500 => diff = +400
  assert.equal(computeClientTimeDiffMs(1000, 1200, 1500), 400);
});

test('evaluateAutoAdaptJson downgrades on CPU/GPU/stutter breach and emits Starship abrStrategy JSON', () => {
  // Healthy metrics -> hold
  const hold = JSON.parse(
    evaluateAutoAdaptJson(
      JSON.stringify({
        cpuUsage: 0.45,
        memoryUsage: 0.55,
        gpu3dUsage: 0.60,
        renderNoStutterRatio: 0.99,
        encodeNoStutterRatio: 0.99,
        pushNoStutterRatio: 0.99,
        currentHeight: 1080,
        currentFps: 60,
        currentBitrateKbps: 6000,
        isPortrait: false,
      })
    )
  );
  assert.equal(hold.action, 'hold');

  // Perf breach (CPU >= 0.90 or GPU >= 0.85) -> downgrade 1080p60 -> 720p30
  const perfDown = JSON.parse(
    evaluateAutoAdaptJson(
      JSON.stringify({
        cpuUsage: 0.93,
        memoryUsage: 0.60,
        gpu3dUsage: 0.88,
        renderNoStutterRatio: 0.82,
        encodeNoStutterRatio: 0.85,
        pushNoStutterRatio: 0.98,
        currentHeight: 1080,
        currentFps: 60,
        currentBitrateKbps: 6000,
        isPortrait: false,
      })
    )
  );
  assert.equal(perfDown.action, 'downgrade');
  assert.equal(perfDown.reason, 'perf');
  assert.equal(perfDown.width, 1280);
  assert.equal(perfDown.height, 720);
  assert.equal(perfDown.fps, 30);
  assert.deepEqual(JSON.parse(perfDown.abrStrategy), {
    up: perfDown.bitrateKbps,
    down: perfDown.minBitrateKbps,
  });

  // Network push stutter breach in portrait mode -> downgrade swaps width/height
  const netDownPortrait = JSON.parse(
    evaluateAutoAdaptJson(
      JSON.stringify({
        cpuUsage: 0.40,
        memoryUsage: 0.50,
        gpu3dUsage: 0.50,
        renderNoStutterRatio: 0.99,
        encodeNoStutterRatio: 0.99,
        pushNoStutterRatio: 0.75,
        currentHeight: 720,
        currentFps: 30,
        currentBitrateKbps: 3000,
        isPortrait: true,
      })
    )
  );
  assert.equal(netDownPortrait.action, 'downgrade');
  assert.equal(netDownPortrait.reason, 'net');
  assert.equal(netDownPortrait.width, 480);
  assert.equal(netDownPortrait.height, 854);
});
