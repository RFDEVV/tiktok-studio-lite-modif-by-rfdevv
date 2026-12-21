'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const {
  AUDIO_FILTER_TYPE,
  AUDIO_FILTER_KINDS,
  AUDIO_FILTER_DEFAULTS,
  normalizeAudioFilterConfig,
  normalizeChannelAudioFilters,
  resolveEffectiveLyraxOptions,
  channelNeedsLyraxDsp,
  channelHasConfiguredLyraxDsp,
  ensureMdspGraphFiles,
  buildNativeAudioFilterPlan,
  createProtoCodec,
  isDefaultAudioDeviceId,
  resolveAudioDeviceForChannel,
  resolveAppAudioTarget,
  normalizeAudioOptions,
  normalizeAecOption,
} = require('../app/protocol_core.js');
const capture = require('../app/runtime/audio_capture.js');
const createAudioRpcHandlers = require('../app/rpc/audio.js');
const createSceneRpcHandlers = require('../app/rpc/scene.js');
const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');

test('AUDIO_FILTER_KINDS normalizes parameters, clamps bounds, and preserves 100% legacy backward compatibility', () => {
  assert.deepEqual(AUDIO_FILTER_KINDS, [
    'noise_suppression',
    'gain',
    'noise_gate',
    'compressor',
    'limiter',
    'equalizer',
    'auto_gain',
    'echo_cancellation',
  ]);
  assert.equal(AUDIO_FILTER_DEFAULTS.noise_suppression.suppressDb, -30);

  // Legacy channel without ch.filters synthesizes mic DSP and leaves speaker/app clean
  assert.deepEqual(
    normalizeChannelAudioFilters({ kind: 'mic', ansOption: 2, agcOption: 0, aecOption: 1 }),
    [
      {
        id: '__legacy_ans__',
        kind: 'noise_suppression',
        name: 'Noise Suppression',
        enabled: true,
        method: 'auto',
        suppressDb: -30,
      },
      {
        id: '__legacy_agc__',
        kind: 'auto_gain',
        name: 'Auto Gain (AGC)',
        enabled: true,
        mode: 'auto',
      },
      {
        id: '__legacy_aec__',
        kind: 'echo_cancellation',
        name: 'Echo Cancellation (AEC)',
        enabled: true,
        mode: 'on',
      },
    ]
  );
  assert.deepEqual(
    normalizeChannelAudioFilters({ kind: 'speaker', ansOption: 2, agcOption: 2, aecOption: 1 }),
    []
  );

  // Parameter clamping & snake_case/camelCase support
  const gate = normalizeAudioFilterConfig({
    id: 'g1',
    kind: 'noise_gate',
    open_threshold_db: -24,
    close_threshold_db: -10, // higher than open -> must clamp to openThresholdDb (-24)
    attack_ms: 0,
    hold_ms: 5000,
    release_ms: 150,
    attenuation_db: -99,
  });
  assert.equal(gate.openThresholdDb, -24);
  assert.equal(gate.closeThresholdDb, -24);
  assert.equal(gate.attackMs, 1);
  assert.equal(gate.holdMs, 1500);
  assert.equal(gate.attenuationDb, -75);

  const comp = normalizeAudioFilterConfig({
    id: 'c1',
    kind: 'compressor',
    ratio: 100,
    threshold_db: -80,
    knee_db: 40,
    attack_ms: 0.01,
    release_ms: 2000,
    output_gain_db: 50,
    auto_makeup_gain: true,
  });
  assert.equal(comp.ratio, 32);
  assert.equal(comp.thresholdDb, -60);
  assert.equal(comp.kneeDb, 24);
  assert.equal(comp.attackMs, 0.1);
  assert.equal(comp.releaseMs, 1000);
  assert.equal(comp.outputGainDb, 32);
  assert.equal(comp.autoMakeupGain, true);

  // Duplicate IDs get deterministically disambiguated; unknown filter kinds are ignored safely
  const list = normalizeChannelAudioFilters({
    kind: 'speaker',
    filters: [
      { id: 'dup', kind: 'gain', gainDb: 6 },
      { id: 'dup', kind: 'limiter', thresholdDb: -3 },
      { id: 'bad', kind: 'nonexistent_vst_stub' },
    ],
  });
  assert.equal(list.length, 2);
  assert.equal(list[0].id, 'dup');
  assert.equal(list[1].id, 'dup__1');
});

test('channelNeedsLyraxDsp and buildNativeAudioFilterPlan route Lyrax mic DSP vs universal Speex + MDSP across mic, speaker, and app', () => {
  const tmpGraphDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-mdsp-plan-'));
  try {
    const micAiChannel = {
      id: 'mic_1',
      kind: 'mic',
      filters: [
        { id: 'ns1', kind: 'noise_suppression', enabled: true, method: 'auto', suppressDb: -42 },
        { id: 'agc1', kind: 'auto_gain', enabled: true, mode: 'auto' },
        { id: 'aec1', kind: 'echo_cancellation', enabled: true, mode: 'on' },
        { id: 'eq1', kind: 'equalizer', enabled: true, lowGainDb: 4, midGainDb: -2, highGainDb: 5 },
      ],
    };
    assert.equal(channelNeedsLyraxDsp(micAiChannel), true);
    assert.equal(channelHasConfiguredLyraxDsp(micAiChannel), true);

    // Primary Lyrax mic: ns1 (method=auto) + agc1 + aec1 map to Lyrax SetAudioUniAttr; eq1 attaches MDSP filterType=4
    const lyraxPlan = buildNativeAudioFilterPlan(micAiChannel, {
      kind: 'mic',
      isLyrax: true,
      mdspGraphDir: tmpGraphDir,
    });
    assert.deepEqual(lyraxPlan.lyraxOptions, { ansOption: 3, agcOption: 0, aecOption: 1 });
    assert.equal(lyraxPlan.nativeFilters.length, 1);
    assert.equal(lyraxPlan.nativeFilters[0].clientFilterId, 'eq1');
    assert.equal(lyraxPlan.nativeFilters[0].filterType, AUDIO_FILTER_TYPE.SAMI_MDSP_EFFECT);

    // Secondary / fallback non-Lyrax mic: ns1 automatically falls back to Speex filterType=1!
    const fallbackMicPlan = buildNativeAudioFilterPlan(micAiChannel, {
      kind: 'mic',
      isLyrax: false,
      mdspGraphDir: tmpGraphDir,
    });
    assert.equal(fallbackMicPlan.nativeFilters.length, 2);
    assert.equal(fallbackMicPlan.nativeFilters[0].clientFilterId, 'ns1');
    assert.equal(
      fallbackMicPlan.nativeFilters[0].filterType,
      AUDIO_FILTER_TYPE.SPEEX_NOISE_SUPPRESS
    );
    assert.deepEqual(fallbackMicPlan.nativeFilters[0].createAudioFilter, {
      enable: true,
      speexNoiseSuppressFilter: { suppressLevel: -42 },
    });
    assert.equal(fallbackMicPlan.nativeFilters[1].clientFilterId, 'eq1');

    // Explicit method='speex' on a Lyrax mic does NOT request Lyrax AINR and attaches Speex filterType=1
    const explicitSpeexMic = {
      id: 'mic_speex',
      kind: 'mic',
      filters: [{ id: 'ns_sp', kind: 'noise_suppression', enabled: true, method: 'speex', suppressDb: -25 }],
    };
    assert.equal(channelNeedsLyraxDsp(explicitSpeexMic), false);
    assert.equal(channelHasConfiguredLyraxDsp(explicitSpeexMic), false);
    const explicitSpeexPlan = buildNativeAudioFilterPlan(explicitSpeexMic, {
      kind: 'mic',
      isLyrax: true,
      mdspGraphDir: tmpGraphDir,
    });
    assert.equal(explicitSpeexPlan.lyraxOptions.ansOption, 0);
    assert.equal(explicitSpeexPlan.nativeFilters.length, 1);
    assert.equal(
      explicitSpeexPlan.nativeFilters[0].filterType,
      AUDIO_FILTER_TYPE.SPEEX_NOISE_SUPPRESS
    );

    // Speaker (Desktop Audio) & App Audio never request Lyrax and support Noise Suppression (Speex) + all 5 MDSP effects
    const desktopChannel = {
      id: 'spk_1',
      kind: 'speaker',
      filters: [
        { id: 'ns_d', kind: 'noise_suppression', enabled: true, suppressDb: -20 },
        { id: 'lim_d', kind: 'limiter', enabled: true, thresholdDb: -3, releaseMs: 80 },
      ],
    };
    assert.equal(channelNeedsLyraxDsp(desktopChannel), false);
    const spkPlan = buildNativeAudioFilterPlan(desktopChannel, {
      kind: 'speaker',
      isLyrax: false,
      mdspGraphDir: tmpGraphDir,
    });
    assert.equal(spkPlan.nativeFilters.length, 2);
    assert.equal(spkPlan.nativeFilters[0].filterType, AUDIO_FILTER_TYPE.SPEEX_NOISE_SUPPRESS);
    assert.equal(spkPlan.nativeFilters[1].filterType, AUDIO_FILTER_TYPE.SAMI_MDSP_EFFECT);
  } finally {
    fs.rmSync(tmpGraphDir, { recursive: true, force: true });
  }
});

test('all 6 ls_audiofilter filter kinds encode cleanly against real 1.41.2 mediasdk_proto.json and emit valid v16.0.0 MDSP graphs', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const CreateReq = codec.root.lookupType('ls_audiofilter.Create.Request');
  const SetReq = codec.root.lookupType('ls_audiofilter.SetAudioFilter.Request');
  const AddReq = codec.root.lookupType('ls_audio.AddFilter.Request');
  const RemoveAudioFilterReq = codec.root.lookupType('ls_audio.RemoveFilter.Request');
  const RemoveReq = codec.root.lookupType('ls_audiofilter.Remove.Request');

  const tmpGraphDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-mdsp-proto-'));
  try {
    const graphs = ensureMdspGraphFiles(tmpGraphDir);
    for (const [key, filePath] of Object.entries(graphs)) {
      assert.equal(fs.existsSync(filePath), true, `missing MDSP graph file for ${key}`);
      const parsed = JSON.parse(fs.readFileSync(filePath, 'utf8'));
      assert.equal(parsed.version, '16.0.0');
      assert.equal(parsed.node_id, 'processor_graph');
      assert.equal(Array.isArray(parsed.nodes) && parsed.nodes.length === 1, true);
    }

    const plan = buildNativeAudioFilterPlan(
      {
        id: 'app_game',
        kind: 'app',
        filters: [
          { id: 'f_ns', kind: 'noise_suppression', enabled: true, method: 'speex', suppressDb: -35 },
          { id: 'f_gate', kind: 'noise_gate', enabled: true, closeThresholdDb: -38, openThresholdDb: -28, attackMs: 15, holdMs: 180, releaseMs: 120, attenuationDb: -65 },
          { id: 'f_comp', kind: 'compressor', enabled: true, ratio: 4.5, thresholdDb: -20, kneeDb: 6, attackMs: 8, releaseMs: 80, outputGainDb: 3, autoMakeupGain: false },
          { id: 'f_eq', kind: 'equalizer', enabled: true, lowGainDb: 4, midGainDb: -2.5, highGainDb: 5 },
          { id: 'f_gain', kind: 'gain', enabled: true, gainDb: 6 },
          { id: 'f_lim', kind: 'limiter', enabled: false, thresholdDb: -1.5, inputGainDb: 2, releaseMs: 50 },
        ],
      },
      { kind: 'app', isLyrax: false, mdspGraphDir: tmpGraphDir }
    );

    assert.equal(plan.nativeFilters.length, 6);

    for (const nf of plan.nativeFilters) {
      const createEnv = codec.encodeRpcCall('ls_audiofilter.Create', `c_${nf.clientFilterId}`, {
        filterType: nf.filterType,
        audioFilter: nf.createAudioFilter,
      });
      const decodedCreate = CreateReq.decode(createEnv.serializedData);
      assert.equal(decodedCreate.filterType, nf.filterType);
      assert.equal(decodedCreate.audioFilter.enable, nf.createAudioFilter.enable);

      const setEnv = codec.encodeRpcCall('ls_audiofilter.SetAudioFilter', `s_${nf.clientFilterId}`, {
        filterId: '9001',
        audioFilter: nf.updateAudioFilter,
      });
      const decodedSet = SetReq.decode(setEnv.serializedData);
      assert.equal(decodedSet.filterId, '9001');
      assert.equal(decodedSet.audioFilter.enable, nf.updateAudioFilter.enable);

      if (nf.filterType === AUDIO_FILTER_TYPE.SPEEX_NOISE_SUPPRESS) {
        assert.equal(decodedCreate.audioFilter.speexNoiseSuppressFilter.suppressLevel, -35);
      } else {
        assert.equal(decodedCreate.filterType, AUDIO_FILTER_TYPE.SAMI_MDSP_EFFECT);
        assert.equal(fs.existsSync(decodedCreate.audioFilter.samiMdspEffectFilter.modelFile), true);
        const paramArr = JSON.parse(decodedCreate.audioFilter.samiMdspEffectFilter.mdspParam);
        assert.equal(Array.isArray(paramArr) && paramArr.length > 0, true);
        for (const item of paramArr) {
          assert.equal(item.portIndex, 0);
          assert.equal(Number.isInteger(item.parameterIndex), true);
          assert.equal(item.value >= 0 && item.value <= 1, true);
        }
      }
    }

    // Verify AddFilter / RemoveFilter / Remove proto messages
    const addEnv = codec.encodeRpcCall('ls_audio.AddFilter', 'add_1', {
      audioId: 'aud_101',
      filterId: 'flt_201',
    });
    assert.equal(AddReq.decode(addEnv.serializedData).filterId, 'flt_201');
    const remAfEnv = codec.encodeRpcCall('ls_audio.RemoveFilter', 'rem_af_1', {
      audioId: 'aud_101',
      filterId: 'flt_201',
    });
    assert.equal(RemoveAudioFilterReq.decode(remAfEnv.serializedData).audioId, 'aud_101');
    const remEnv = codec.encodeRpcCall('ls_audiofilter.Remove', 'rem_1', { filterId: 'flt_201' });
    assert.equal(RemoveReq.decode(remEnv.serializedData).filterId, 'flt_201');
  } finally {
    fs.rmSync(tmpGraphDir, { recursive: true, force: true });
  }
});

test('audio_capture reconciles filter chains in-place (0 ms SetAudioFilter), reorders stacks cleanly, serializes rapid slider updates, and cleans up on releaseCapture', async () => {
  const tmpGraphDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-mdsp-cap-'));
  try {
    const calls = [];
    let nextFilterNum = 500;
    const state = {
      mediaSdkReady: true,
      shuttingDown: false,
      mdspGraphDir: tmpGraphDir,
      audioChannelMap: new Map(),
      rawAudioPeaks: new Map(),
    };

    const callMediaSdk = async (method, payload) => {
      calls.push({ method, payload: JSON.parse(JSON.stringify(payload)) });
      if (method === 'ls_audio.CreateWASAudio') return { audioId: 'was_spk_1' };
      if (method === 'ls_audio.StartAudioCapture') return { audioCaptureId: 'cap_spk_1' };
      if (method === 'ls_audiofilter.Create') {
        nextFilterNum += 1;
        return { filterId: `mf_${nextFilterNum}` };
      }
      return {};
    };

    const initialChannel = {
      id: 'aud_spk_default',
      kind: 'speaker',
      volume: 1.0,
      muted: false,
      filters: [
        { id: 'flt_ns', kind: 'noise_suppression', enabled: true, suppressDb: -25 },
        { id: 'flt_gain', kind: 'gain', enabled: true, gainDb: 3.0 },
        { id: 'flt_lim', kind: 'limiter', enabled: true, thresholdDb: -6.0, releaseMs: 60 },
      ],
    };

    const entry = await capture.openCapture(
      callMediaSdk,
      state,
      {
        ch: initialChannel,
        normKind: 'speaker',
        deviceId: 'spk_realtek',
        device: { id: 'spk_realtek', name: 'Speakers' },
        usesDefault: true,
      },
      false
    );
    state.audioChannelMap.set('aud_spk_default', entry);

    assert.deepEqual(
      entry.filterChain.map((f) => ({ id: f.clientFilterId, kind: f.kind, mf: f.mediaFilterId })),
      [
        { id: 'flt_ns', kind: 'noise_suppression', mf: 'mf_501' },
        { id: 'flt_gain', kind: 'gain', mf: 'mf_502' },
        { id: 'flt_lim', kind: 'limiter', mf: 'mf_503' },
      ]
    );

    const audioHandlers = createAudioRpcHandlers({
      callMediaSdk,
      state,
      resolveAndSyncMonitorDevice: async () => '',
      reconcileVisualAudioMonitors: async () => {},
    });

    // 1. Partial fader update (omitting filters) MUST preserve entry.filterChain with 0 filter RPCs!
    calls.length = 0;
    await audioHandlers['mediasdk.updateAudioChannel']({
      id: 'aud_spk_default',
      volume: 0.75,
    });
    assert.deepEqual(
      calls.map((c) => c.method),
      ['ls_audio.SetAudioUniAttr']
    );
    assert.equal(entry.filterChain.length, 3);

    // 2. Slider drag + enabled toggle (same stack order) MUST update in-place via SetAudioFilter (0 RemoveFilter / 0 reopen)
    calls.length = 0;
    await audioHandlers['mediasdk.updateAudioChannel']({
      id: 'aud_spk_default',
      filters: [
        { id: 'flt_ns', kind: 'noise_suppression', enabled: true, suppressDb: -25 }, // unchanged
        { id: 'flt_gain', kind: 'gain', enabled: true, gainDb: 9.5 }, // changed gainDb
        { id: 'flt_lim', kind: 'limiter', enabled: false, thresholdDb: -6.0, releaseMs: 60 }, // toggled enabled
      ],
    });
    assert.deepEqual(
      calls.map((c) => ({ method: c.method, filterId: c.payload.filterId, enable: c.payload.audioFilter?.enable })),
      [
        { method: 'ls_audiofilter.SetAudioFilter', filterId: 'mf_502', enable: true },
        { method: 'ls_audiofilter.SetAudioFilter', filterId: 'mf_503', enable: false },
      ]
    );

    // 3. Reordering [flt_ns, flt_gain, flt_lim] -> [flt_ns, flt_lim, flt_gain] keeps flt_ns (mf_501),
    // detaches mf_503 then mf_502, and creates+adds flt_lim then flt_gain in exact new order!
    calls.length = 0;
    await audioHandlers['mediasdk.updateAudioChannel']({
      id: 'aud_spk_default',
      filters: [
        { id: 'flt_ns', kind: 'noise_suppression', enabled: true, suppressDb: -25 },
        { id: 'flt_lim', kind: 'limiter', enabled: true, thresholdDb: -4.0, releaseMs: 60 },
        { id: 'flt_gain', kind: 'gain', enabled: true, gainDb: 9.5 },
      ],
    });
    assert.deepEqual(
      calls.map((c) => `${c.method}:${c.payload.filterId || c.payload.filterType}`),
      [
        'ls_audio.RemoveFilter:mf_503',
        'ls_audiofilter.Remove:mf_503',
        'ls_audio.RemoveFilter:mf_502',
        'ls_audiofilter.Remove:mf_502',
        'ls_audiofilter.Create:4',
        'ls_audio.AddFilter:mf_504',
        'ls_audiofilter.Create:4',
        'ls_audio.AddFilter:mf_505',
      ]
    );
    assert.deepEqual(
      entry.filterChain.map((f) => f.clientFilterId),
      ['flt_ns', 'flt_lim', 'flt_gain']
    );

    // 4. Rapid concurrent applyControls bursts serialize without duplicate Create calls
    calls.length = 0;
    const p1 = audioHandlers['mediasdk.updateAudioChannel']({
      id: 'aud_spk_default',
      filters: [
        { id: 'flt_ns', kind: 'noise_suppression', enabled: true, suppressDb: -25 },
        { id: 'flt_lim', kind: 'limiter', enabled: true, thresholdDb: -4.0, releaseMs: 60 },
        { id: 'flt_gain', kind: 'gain', enabled: true, gainDb: 4.0 },
        { id: 'flt_eq', kind: 'equalizer', enabled: true, lowGainDb: 2, midGainDb: 0, highGainDb: 3 },
      ],
    });
    const p2 = audioHandlers['mediasdk.updateAudioChannel']({
      id: 'aud_spk_default',
      filters: [
        { id: 'flt_ns', kind: 'noise_suppression', enabled: true, suppressDb: -25 },
        { id: 'flt_lim', kind: 'limiter', enabled: true, thresholdDb: -4.0, releaseMs: 60 },
        { id: 'flt_gain', kind: 'gain', enabled: true, gainDb: 6.0 },
        { id: 'flt_eq', kind: 'equalizer', enabled: true, lowGainDb: 5, midGainDb: -1, highGainDb: 4 },
      ],
    });
    await Promise.all([p1, p2]);
    assert.equal(
      calls.filter((c) => c.method === 'ls_audiofilter.Create').length,
      1,
      'concurrent updates must create flt_eq exactly once'
    );
    assert.equal(entry.filterChain.length, 4);

    // 5. releaseCapture detaches & destroys all 4 filters before StopAudioCapture & RemoveAudio
    calls.length = 0;
    await capture.releaseCapture(callMediaSdk, state, entry);
    assert.equal(entry.filterChain.length, 0);
    const methods = calls.map((c) => c.method);
    assert.equal(methods.filter((m) => m === 'ls_audio.RemoveFilter').length, 4);
    assert.equal(methods.filter((m) => m === 'ls_audiofilter.Remove').length, 4);
    assert.equal(methods[methods.length - 2], 'ls_audio.StopAudioCapture');
    assert.equal(methods[methods.length - 1], 'ls_audio.RemoveAudio');
  } finally {
    fs.rmSync(tmpGraphDir, { recursive: true, force: true });
  }
});

test('syncObsScene keeps primary Lyrax mic open without device reopen when toggling Lyrax noise_suppression enabled on/off', async () => {
  const tmpGraphDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-mdsp-scene-'));
  try {
    const calls = [];
    const state = {
      mediaSdkReady: true,
      shuttingDown: false,
      mdspGraphDir: tmpGraphDir,
      activeCanvasId: 'canvas_1',
      activeVisualIds: [],
      visualLayerMap: new Map(),
      audioChannelMap: new Map(),
      rawAudioPeaks: new Map(),
      pendingTransitionCleanups: new Map(),
      lastCanvasW: 1920,
      lastCanvasH: 1080,
    };
    const callMediaSdk = async (method, payload) => {
      calls.push({ method, payload: JSON.parse(JSON.stringify(payload || {})) });
      if (method === 'ls_audio.EnumCaptureAudio') {
        return { audioDevices: [{ id: 'mic_usb', name: 'USB Mic' }] };
      }
      if (method === 'ls_audio.EnumRenderAudio') {
        return { audioDevices: [{ id: 'spk_out', name: 'Speakers' }] };
      }
      if (method === 'ls_audio.CreateWASAudio') return { audioId: 'lyrax_mic_1' };
      if (method === 'ls_audio.StartAudioCapture') return { audioCaptureId: 'cap_mic_1' };
      if (method === 'ls_audiofilter.Create') return { filterId: 'mf_comp_1' };
      return {};
    };

    const sceneHandlers = createSceneRpcHandlers({
      state,
      callMediaSdk,
      initMediaSdk: async () => {},
      ensureCanvasReady: async () => {},
      ensureCanvasTransitionFilter: async () => '',
      ensureHeadlessSharedTextureSurface: async () => '',
      applyLayoutCanvasViewport: async () => {},
      elevateMediaProcessPriorities: () => {},
      clearGameFallbackTimer: () => {},
      clearVisualResyncTimer: () => {},
      destroyBrowserSource: async () => {},
      destroyEntryVisualFilters: async () => {},
      cleanupDeferredTransitionScene: async () => {},
      layoutCanvasId: 'canvas_1',
      isDefaultAudioDeviceId,
      resolveAudioDeviceForChannel,
      resolveAppAudioTarget,
      isProcessPidAlive: () => true,
      filterEnumeratedAppAudios: (d) => d || [],
      mergeCaptureWindows: () => [],
      normalizeAudioOptions,
      normalizeAecOption,
      orderVisualIdsTopToBottom: (ids) => ids,
      resolveAndSyncMonitorDevice: async () => '',
      sendEvent: () => {},
      shouldUseMediaSdkSceneTransition: () => false,
      flushAllDeferredTransitionScenes: async () => {},
    });

    await sceneHandlers['mediasdk.syncObsScene']({
      width: 1920,
      height: 1080,
      layers: [],
      audioChannels: [
        {
          id: 'aud_mic_default',
          kind: 'mic',
          device: { id: 'default', name: 'Default' },
          volume: 1.0,
          muted: false,
          filters: [
            { id: 'ns_1', kind: 'noise_suppression', enabled: true, method: 'auto', suppressDb: -30 },
            { id: 'comp_1', kind: 'compressor', enabled: true, ratio: 4, thresholdDb: -18 },
          ],
        },
      ],
    });

    const createWasCalls1 = calls.filter((c) => c.method === 'ls_audio.CreateWASAudio');
    assert.equal(createWasCalls1.length, 1);
    assert.equal(createWasCalls1[0].payload.isLyrax, true);

    // Toggle ns_1 enabled: false -> MUST NOT reopen WASAudio; updates SetAudioUniAttr({ ansOption: 0 })!
    calls.length = 0;
    await sceneHandlers['mediasdk.syncObsScene']({
      width: 1920,
      height: 1080,
      layers: [],
      audioChannels: [
        {
          id: 'aud_mic_default',
          kind: 'mic',
          device: { id: 'default', name: 'Default' },
          volume: 1.0,
          muted: false,
          filters: [
            { id: 'ns_1', kind: 'noise_suppression', enabled: false, method: 'auto', suppressDb: -30 },
            { id: 'comp_1', kind: 'compressor', enabled: true, ratio: 4, thresholdDb: -18 },
          ],
        },
      ],
    });
    assert.equal(calls.filter((c) => c.method === 'ls_audio.CreateWASAudio').length, 0);
    assert.equal(calls.filter((c) => c.method === 'ls_audio.RemoveAudio').length, 0);
    const setAttrCall = calls.find((c) => c.method === 'ls_audio.SetAudioUniAttr');
    assert.ok(setAttrCall);
    assert.equal(setAttrCall.payload.audioUniAttr.ansOption, 0);
  } finally {
    fs.rmSync(tmpGraphDir, { recursive: true, force: true });
  }
});
