'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { createCaptureGuard, hasSentVideo } = require('../app/runtime/capture_guard.js');
const createSceneRpcHandlers = require('../app/rpc/scene.js');
const { orderVisualIdsTopToBottom, buildSceneLayerSignature, layoutCanvasId, filterEnumeratedAppAudios } = require('../app/protocol_core.js');

function capture(backend = 'ls_monitor') {
  const layer = { id: 'screen', kind: backend === 'ls_game' ? 'game' : 'monitor' };
  const original = { layer, visualId: 'old', backend, matchedLive: true, monitorType: 1, windowParam: { hwnd: 11 } };
  const state = {
    activeCanvasId: 'canvas', activeSceneId: 'program', activeLayoutMode: 0, isStreaming: true,
    activeClientSceneId: 'scene1', usingLayoutScene: true, mediaSdkReady: true,
    activeVisualIds: ['old', 'alert'], visualRuntimeState: new Map(),
    visualLayerMap: new Map([['screen', original], ['overlay', { visualId: 'alert', backend: 'ls_image' }]]),
    pendingTransitionCleanups: new Map(), audioChannelMap: new Map(), sceneSwitchSeq: 0,
  };
  const calls = [];
  const textures = { old: false, replacement: true, alert: true };
  const failures = new Set();
  const trace = name => (...args) => calls.push([name, ...args]);
  const ctx = {
    state, orderVisualIdsTopToBottom, buildSceneLayerSignature, layoutCanvasId, filterEnumeratedAppAudios,
    clearVisualResyncTimer: trace('clear'), clearGameFallbackTimer: trace('clearGame'),
    destroyEntryVisualFilters: trace('removeFilters'), configureReplacement: trace('configure'),
    debugBridgeCatch: trace('error'), sendEvent: trace('event'),
    readVisualFrame: async () => null,
    createReplacement: async entry => ({ visualId: 'replacement', backend: entry.backend, monitorType: 2 }),
    async callMediaSdk(method, params) {
      calls.push([method, params]);
      if (failures.has(method)) throw new Error(method);
      if (method === 'ls_visual.CheckVisualTexture') return { textureReady: textures[params.visualId] };
      if (method === 'ls_source.CreateSource') return { sourceId: 'next-frame' };
      if (method === 'ls_layout.CreateScene') {
        const portrait = params.sceneInfo.layoutMode === 1;
        return { sceneId: 'incoming', canvasIds: portrait ? ['0', 'next'] : ['next', '0'] };
      }
      return {};
    },
  };
  return { ctx, state, calls, failures, textures, original, layer, guard: createCaptureGuard(ctx) };
}

test('audio-only traffic and a connected socket are not outgoing LIVE video', () => {
  assert.equal(hasSentVideo({ sendBitrate: 160, audioSendBitrate: 160, totalVideoPackets: '0' }), false);
  assert.equal(hasSentVideo({ videoSendBitrate: 2100 }), true);
  assert.equal(hasSentVideo({ totalVideoPackets: '1' }), true);
});

test('a transparent alert cannot satisfy preflight when screen capture creation failed', async () => {
  const { state, guard, layer } = capture();
  state.visualLayerMap.delete('screen');
  state.activeVisualIds = ['alert'];
  await assert.rejects(guard.beforeLive([layer, { kind: 'alert_box', id: 'overlay' }]), /No video frame/);
  const ready = capture();
  ready.textures.old = true;
  await ready.guard.beforeLive([ready.layer]);
  assert.deepEqual(ready.state.activeVisualIds, ['old', 'alert']);
});

test('preflight distinguishes a missing window and a failed camera from a working overlay', async () => {
  const { state, guard } = capture();
  state.visualLayerMap.delete('screen');
  state.activeVisualIds = ['alert'];
  const overlay = { id: 'overlay', kind: 'alert_box' };
  const phone = { id: 'phone', kind: 'window', name: 'Phone screen' };
  await assert.rejects(guard.beforeLive([overlay, phone], {
    waitingWindows: [{ id: 'phone', name: 'Phone screen' }],
  }), /Open Phone screen/);
  const camera = { id: 'cam', kind: 'camera' };
  await assert.rejects(guard.beforeLive([overlay, camera], {
    sourceFailures: new Map([[camera.id, new Error('Webcam: Camera already in use')]]),
  }), /Webcam: Camera already in use/);
});

test('preflight gives slow video a chance after a missed SDK reply without swapping the source', async t => {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'] });
  const { ctx, state, calls, layer } = capture();
  const invoke = ctx.callMediaSdk;
  const start = Date.now();
  let probes = 0;
  ctx.callMediaSdk = async (method, params) => {
    if (method !== 'ls_visual.CheckVisualTexture') return invoke(method, params);
    if (++probes === 1) throw new Error('busy');
    return { textureReady: Date.now() - start >= 2200 };
  };
  const check = createCaptureGuard(ctx).beforeLive([layer]);
  for (let i = 0; i < 23; i++) {
    await new Promise(resolve => setImmediate(resolve));
    t.mock.timers.tick(100);
  }
  await check;
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
  assert.ok(!calls.some(([op]) => op === 'ls_canvas.RemoveLayers'));
});

test('unconfirmed video cannot start LIVE or trigger a destructive fallback', async t => {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'] });
  const { failures, guard, layer, state, calls } = capture();
  failures.add('ls_visual.CheckVisualTexture');
  const check = assert.rejects(guard.beforeLive([{ ...layer, name: 'Display 2' }]), /Could not verify video from Display 2/);
  await new Promise(resolve => setImmediate(resolve));
  t.mock.timers.tick(4000);
  await check;
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
  assert.ok(!calls.some(([op]) => op === 'ls_canvas.RemoveLayers'));
});

test('a compatibility window with no frames switches to a verified WGC source on the same window', async t => {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'] });
  const { guard, original, state, layer } = capture('ls_window');
  original.method = 'window_gdi_client';
  layer.kind = 'window';
  const check = guard.beforeLive([layer]);
  await new Promise(resolve => setImmediate(resolve));
  t.mock.timers.tick(4000);
  await check;
  const active = state.visualLayerMap.get('screen');
  assert.equal(active.visualId, 'replacement');
  assert.equal(active.windowParam.hwnd, original.windowParam.hwnd);
  assert.deepEqual(state.activeVisualIds, ['replacement', 'alert']);
});

test('a camera with no frames still blocks LIVE and identifies the affected source', async t => {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'] });
  const { guard, layer, state } = capture('ls_camera');
  const check = assert.rejects(guard.beforeLive([{ ...layer, name: 'USB Cam', kind: 'camera' }]),
    /No video frame from USB Cam.*Close other camera apps/);
  await new Promise(resolve => setImmediate(resolve));
  t.mock.timers.tick(4000);
  await check;
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
});

test('a moving SDK capture survives a negative or unanswered texture check without swapping', async t => {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'] });
  for (const [kind, backend] of [
    ['monitor', 'ls_monitor'], ['game', 'ls_game'], ['window', 'ls_game_client_wgc'],
    ['camera', 'ls_camera'], ['mobile_cast', 'ls_bytelink'], ['media', 'ls_fav'],
  ]) {
    const { ctx, state, failures, layer } = capture(backend);
    if (kind === 'window' || kind === 'camera') failures.add('ls_visual.CheckVisualTexture');
    let frame = 0;
    const guard = createCaptureGuard({ ...ctx, readVisualFrame: async id =>
      id === 'old' ? Buffer.from([51, 72, ++frame, 255]) : null });
    const check = guard.beforeLive([{ ...layer, kind }, { id: 'overlay', kind: 'alert_box' }]);
    await new Promise(resolve => setImmediate(resolve));
    t.mock.timers.tick(4000);
    await new Promise(resolve => setImmediate(resolve));
    t.mock.timers.tick(250);
    await check;
    assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
    assert.equal(frame, 2);
  }
});

test('a frozen frame, absent frame or failed readback cannot be rescued by an animated overlay', async t => {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'] });
  for (const mode of ['frozen', 'empty', 'error']) {
    const { ctx, state, layer } = capture('ls_window');
    let n = 0;
    const guard = createCaptureGuard({ ...ctx, readVisualFrame: async id => {
      if (id === 'alert') return Buffer.from([++n, 51, 72, 255]);
      if (mode === 'error') throw new Error('Snapshot unavailable');
      return mode === 'frozen' ? Buffer.from([90, 70, 30, 255]) : null;
    } });
    const check = assert.rejects(guard.beforeLive([
      { ...layer, kind: 'window', name: 'Phone' }, { id: 'overlay', kind: 'alert_box' },
    ]), /No video frame from Phone/);
    await new Promise(resolve => setImmediate(resolve));
    t.mock.timers.tick(4000);
    await new Promise(resolve => setImmediate(resolve));
    t.mock.timers.tick(250);
    await check;
    assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
  }
});

test('a moving game is not replaced by a delayed recovery timer or marked lost on air', async t => {
  t.mock.timers.enable({ apis: ['Date', 'setTimeout'] });
  const { ctx, state, calls, original } = capture('ls_game');
  let n = 0;
  const guard = createCaptureGuard({ ...ctx, readVisualFrame: async () => Buffer.from([++n]) });
  const timer = guard.recover('screen', original);
  await new Promise(resolve => setImmediate(resolve));
  t.mock.timers.tick(250);
  assert.equal(await timer, false);
  await guard.monitor();
  const second = guard.monitor();
  await new Promise(resolve => setImmediate(resolve));
  t.mock.timers.tick(250);
  await second;
  assert.deepEqual(guard.takeScreenChecks(), { ready: 1, missing: 0, unknown: 0 });
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
  assert.ok(!calls.some(([op, event]) => op === 'event' && event === 'bridge.warn'));
});

test('a ready but off-canvas capture cannot pass portrait preflight behind an alert', async () => {
  const { guard, state, textures, layer } = capture();
  Object.assign(state, { canvasWidth: 720, canvasHeight: 1280 });
  textures.old = true;
  Object.assign(layer, { x: 720, y: 40, width: 320, height: 180 });
  const overlay = { id: 'overlay', kind: 'alert_box', x: 1, y: 1, width: 540, height: 100 };
  await assert.rejects(guard.beforeLive([layer, overlay]), /outside the canvas/);
  layer.x = -80;
  await guard.beforeLive([layer, overlay]);
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
});

test('a fast Alert Box file swap stays attached on the next full sync', async () => {
  const { ctx, state } = capture();
  const entry = state.visualLayerMap.get('overlay');
  const layer = { kind: 'alert_box', id: 'overlay', sourceKey: 'old.png', imagePath: 'old.png', payload: { path: 'old.png' } };
  Object.assign(entry, { kind: layer.kind, layer, signature: buildSceneLayerSignature(layer) });
  const handlers = createSceneRpcHandlers({ ...ctx, fs: require('node:fs') });
  const result = await handlers['mediasdk.setImageFile']({ id: 'overlay', path: __filename });
  assert.equal(result.visualId, 'alert');
  assert.equal(entry.signature, buildSceneLayerSignature({ kind: 'alert_box', id: 'overlay',
    sourceKey: __filename, imagePath: __filename, payload: { path: __filename } }));
});

test('LIVE stats distinguish lost screen textures from timeouts without sharing layer details', async () => {
  const { ctx, guard, state, textures, failures } = capture();
  state.activeStreamId = 'live';
  const getStats = require('../app/rpc/stream.js')({ ...ctx, captureGuard: guard })['mediasdk.getStats'];
  async function poll() {
    const { screenChecks } = await getStats();
    // Let the asynchronous monitor finish before the next simulated poll.
    await new Promise(resolve => setImmediate(resolve));
    return screenChecks;
  }
  assert.equal(await poll(), null);
  textures.old = true;
  assert.deepEqual(await poll(), { ready: 0, missing: 1, unknown: 0 });
  failures.add('ls_visual.CheckVisualTexture');
  assert.deepEqual(await poll(), { ready: 1, missing: 0, unknown: 0 });
  state.isStreaming = false;
  assert.deepEqual(await poll(), { ready: 0, missing: 0, unknown: 1 });
  assert.equal(await poll(), null);
});

test('one late frame does not switch backends; sustained loss preserves overlay order', async () => {
  const { guard, state, textures, calls } = capture();
  await guard.monitor();
  textures.old = true;
  await guard.monitor();
  textures.old = false;
  await guard.monitor();
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
  await guard.monitor();
  assert.deepEqual(state.activeVisualIds, ['replacement', 'alert']);
  const finalOrder = calls.filter(([op]) => op === 'ls_layout.ResetOrder').at(-1)[1].visualIds;
  assert.deepEqual(finalOrder.filter(id => id !== 'old'), ['alert', 'replacement']);
  const ready = calls.findIndex(([op, data]) => op === 'ls_visual.CheckVisualTexture' && data.visualId === 'replacement');
  assert.ok(ready >= 0 && ready < calls.findIndex(([op]) => op === 'ls_canvas.RemoveLayers'));
});

test('a window wrapper without a texture can recover without replacing a healthy window', async () => {
  const { guard, original, state, textures } = capture('ls_game_client_wgc');
  textures.old = true;
  assert.equal(await guard.recover('screen', original), false);
  assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
  textures.old = false;
  assert.equal(await guard.recover('screen', original), true);
  assert.deepEqual(state.activeVisualIds, ['replacement', 'alert']);
  assert.equal(state.visualLayerMap.get('screen').windowParam.hwnd, original.windowParam.hwnd);
});

test('failed fallback attachment or missing texture preserves the original game layer', async () => {
  for (const mode of ['attach', 'texture']) {
    const { guard, failures, state, calls, original, textures } = capture('ls_game');
    if (mode === 'attach') {
      failures.add('ls_layout.AddVisuals');
      failures.add('ls_canvas.AddLayers');
    } else {
      textures.replacement = undefined;
    }
    assert.equal(await guard.recover('screen', original), false);
    assert.equal(state.visualLayerMap.get('screen'), original);
    assert.deepEqual(state.activeVisualIds, ['old', 'alert']);
    assert.deepEqual(calls.filter(([op]) => op === 'ls_visual.Remove').map(([, data]) => data.visualIds), [['replacement']]);
  }
});

test('a rejected overlay frame keeps the last visible image and releases only the new one', async () => {
  const { state, ctx, calls, failures } = capture();
  const entry = state.visualLayerMap.get('overlay');
  Object.assign(entry, { kind: 'alert_box', sourceId: 'previous', layer: { imagePath: 'visible.png' } });
  failures.add('ls_layer.UpdateLayerSource');
  const handlers = createSceneRpcHandlers({ ...ctx, fs: require('node:fs') });
  await assert.rejects(handlers['mediasdk.setImageFile']({ id: 'overlay', path: __filename }), /UpdateLayerSource/);
  assert.equal(entry.layer.imagePath, 'visible.png');
  assert.equal(entry.sourceId, 'previous');
  assert.deepEqual(calls.filter(([op]) => op === 'ls_source.DestorySource').map(([, p]) => p.sourceIds), [['next-frame']]);
});

test('a scene refresh preserves a working mic after failed DSP startup and transient default lookup', async () => {
  const { state, ctx } = capture();
  const protocol = require('../app/protocol_core.js');
  state.visualLayerMap.clear();
  state.activeVisualIds = [];
  state.rawAudioPeaks = new Map();
  state.mediaSdkReady = true;
  const actions = [];
  let missingDefault = false;
  const handlers = createSceneRpcHandlers({
    ...protocol, ...ctx, initMediaSdk: async () => {}, elevateMediaProcessPriorities: () => {},
    ensureCanvasReady: async () => {}, ensureHeadlessSharedTextureSurface: async () => {},
    shouldUseMediaSdkSceneTransition: () => false,
    async callMediaSdk(method, params) {
      if (method === 'ls_audio.GetDefaultInput') {
        if (missingDefault) throw new Error('USB busy');
        return { audioDevice: { id: 'selected' } };
      }
      if (method === 'ls_audio.EnumCaptureAudio') return { audioDevices: [{ id: 'other' }] };
      if (!method.startsWith('ls_audio.')) return ctx.callMediaSdk(method, params);
      actions.push(method);
      if (method === 'ls_audio.CreateWASAudio') return { audioId: params.isLyrax ? 'dsp' : 'raw' };
      if (method === 'ls_audio.StartAudioCapture' && params.audioId === 'dsp') throw new Error('DSP unavailable');
      return {};
    },
  });
  const sync = handlers['mediasdk.syncObsScene'];
  const audioChannels = [{ id: 'mic', kind: 'mic', device: { id: 'default' }, ansOption: 2, mono: true }];
  const first = await sync({ width: 720, height: 1280, layers: [], audioChannels });
  assert.equal(first.audioCount, 1);
  assert.equal(state.audioChannelMap.get('mic').audioId, 'raw');
  assert.ok(actions.includes('ls_audio.RemoveAudio'));
  actions.length = 0;
  missingDefault = true;
  const next = await sync({ width: 1280, height: 720, layers: [], audioChannels });
  assert.equal(next.audioCount, 1);
  assert.equal(state.audioChannelMap.get('mic').deviceId, 'selected');
  assert.deepEqual(actions, []);
});

test('a missing game waits without disturbing the scene and reconnects to an SDK-omitted Win32 window', async () => {
  for (const [width, height] of [[720, 1280], [1280, 720]]) {
    const { state, ctx, calls } = capture();
    state.visualLayerMap.clear();
    state.activeVisualIds = [];
    const saved = { hwnd: '21', pid: '10', executeName: 'javaw.exe', className: 'SDL_app', titleName: 'Minecraft 26.4' };
    const layers = [{ id: 'mc', name: 'Minecraft', kind: 'game', payload: saved, sourceWidth: 854, sourceHeight: 480 }];
    const handlers = createSceneRpcHandlers({
      ...require('../app/protocol_core.js'), ...ctx,
      initMediaSdk: async () => {}, elevateMediaProcessPriorities: () => {},
      ensureCanvasReady: async () => {}, ensureHeadlessSharedTextureSurface: async () => {},
      destroyBrowserSource: () => {}, shouldUseMediaSdkSceneTransition: () => false,
      recordAppliedVisualUniAttr: () => {}, syncVisualFiltersForEntry: async () => {},
      buildVisualUniAttrForEntry: entry => entry.layer, refreshVisualClientCrop: async () => {},
      createVisualForLayer: async (_, w, h, fps, sources) => ({
        visualId: 'game-' + sources.target.windowParam.hwnd, backend: 'ls_window', ...sources.target,
      }),
    });
    const sync = handlers['mediasdk.syncObsScene'];
    const probe = handlers['mediasdk.probeWindows'];
    const scene = { width, height, layers };
    const { waitingWindows, visualCount } = await sync(scene);
    assert.equal(visualCount, 0);
    assert.equal(waitingWindows[0].name, 'Minecraft');
    assert.equal(calls.some(([op, name]) => op === 'event' && name === 'bridge.warn'), false);
    await assert.rejects(sync({ ...scene, prepareLive: true }), /Open Minecraft/);
    const nativeWindows = [{ ...saved, hwnd: '22', pid: 99, titleName: 'Minecraft 26.4 - Singleplayer' }];
    assert.equal((await probe({ waitingWindows, nativeWindows })).found, true);
    const attached = await sync({ ...scene, nativeWindows });
    assert.equal(attached.layers[0].previewHwnd, '22');
    assert.equal(attached.waitingWindows.length, 0);
    assert.equal((await sync(scene)).waitingWindows[0].id, 'mc');
    assert.deepEqual(state.activeVisualIds, []);
    nativeWindows[0].hwnd = '23';
    assert.equal((await sync({ ...scene, nativeWindows })).layers[0].previewHwnd, '23');
    assert.equal(saved.hwnd, '21');
  }
});

test('a partially rejected scene still renders its media and alert in either orientation', async () => {
  for (const portrait of [false, true]) {
    const { state, ctx, calls } = capture();
    state.visualLayerMap.clear();
    state.activeVisualIds = [];
    state.activeLayoutMode = Number(portrait);
    const invoke = async (method, params) => {
      if (method === 'ls_layout.AddVisuals') {
        if (params.visualIds.length === 1) {
          assert.deepEqual(params.visualIds, ['bad']);
          throw new Error('ls_layout.AddVisuals failed (code 12)');
        }
        return { failedVisualIds: ['bad'] };
      }
      assert.notEqual(method, 'ls_canvas.AddLayers');
      return ctx.callMediaSdk(method, params);
    };
    const trace = name => async (...args) => { calls.push([name, ...args]); };
    const handlers = createSceneRpcHandlers({ ...ctx, callMediaSdk: invoke,
      initMediaSdk: trace('init'), elevateMediaProcessPriorities: trace('priority'),
      ensureCanvasReady: trace('canvas'), ensureHeadlessSharedTextureSurface: trace('surface'),
      shouldUseMediaSdkSceneTransition: () => false, buildVisualUniAttrForEntry: entry => entry.layer,
      recordAppliedVisualUniAttr: trace('attr'), syncVisualFiltersForEntry: trace('filters'),
      destroyBrowserSource: trace('close'),
      createVisualForLayer: async l => ({ visualId: l.id, backend: l.kind === 'media' ? 'ls_fav' : 'ls_image' }),
    });
    const result = await handlers['mediasdk.syncObsScene']({
      width: portrait ? 720 : 1280, height: portrait ? 1280 : 720,
      layers: [{ id: 'clip', kind: 'media' }, { id: 'bad', kind: 'image' }, { id: 'alert', kind: 'browser' }],
    });
    assert.deepEqual(result.layers.map(l => l.id), ['clip', 'alert']);
    assert.deepEqual(state.activeVisualIds, ['clip', 'alert']);
    assert.deepEqual(calls.find(([op]) => op === 'ls_layout.ResetOrder')[1].visualIds, ['alert', 'clip']);
    assert.deepEqual(calls.find(([op]) => op === 'ls_visual.Remove')[1].visualIds, ['bad']);
    assert.ok(calls.some(([op, name, data]) => op === 'event' && name === 'bridge.warn' &&
      data.layerId === 'bad' && data.message.includes('code 12')));
  }
});

test('portrait transitions bind the new display only after SwitchScene and repair compact viewport drift', async () => {
  const {ctx, state, calls} = capture();
  state.activeLayoutMode = 1;
  state.stTextureWidth = 396;
  state.stTextureHeight = 704;
  state.stTextureHandle = 55;
  state.mediaServerPid = 11;
  const noop = async () => {};
  let reads = 0;
  const handlers = createSceneRpcHandlers({...ctx, initMediaSdk:noop, ensureCanvasReady:noop,
    shouldUseMediaSdkSceneTransition:()=>true, flushAllDeferredTransitionScenes:noop,
    ensureCanvasTransitionFilter:noop, cleanupDeferredTransitionScene:noop,
    elevateMediaProcessPriorities:noop,
    createVisualForLayer: async l => ({visualId:l.id,backend:'ls_image'}),
    buildVisualUniAttrForEntry: (entry, layer, w, h) => ({width:layer.width,height:layer.height,w,h}),
    recordAppliedVisualUniAttr:noop, syncVisualFiltersForEntry:noop,
    ensureHeadlessSharedTextureSurface:async () => {
      calls.push(['display', state.activeCanvasId]);
      return state.activeCanvasId === 'next';
    },
    applyLayoutCanvasViewport:async (...args) => { calls.push(['viewport', ...args]); },
    callMediaSdk: async (op,params) => {
      if (op !== 'ls_canvas.GetCanvasInfo') return ctx.callMediaSdk(op,params);
      assert.equal(params.canvasId,'next');
      return {canvasInfo:{viewRect: ++reads === 1 ? {width:396,height:704} : {width:1080,height:1920},
        outputSize:{x:1080,y:1920}}};
    },
  });
  const layer = {id:'banner',kind:'image',width:405,height:260,x:28,y:44};
  const result = await handlers['mediasdk.syncObsScene']({width:1080,height:1920,sceneId:'scene2',layers:[layer]});
  const transform = calls.findLastIndex(([op])=>op==='ls_visual.SetVisualUniAttr');
  assert.ok(transform > calls.findLastIndex(([op])=>op==='viewport'));
  assert.deepEqual(calls[transform][1].visualUniAttr,{width:405,height:260,w:1080,h:1920});
  assert.deepEqual([layer.x,layer.y,layer.width,layer.height],[28,44,405,260]);
  const events = calls.filter(([op])=>['display','viewport','ls_layout.SwitchScene'].includes(op));
  assert.deepEqual(events.map(([op])=>op),['display','viewport','ls_layout.SwitchScene','display','viewport','viewport']);
  for (const args of events.filter(([op])=>op==='viewport')) {
    assert.deepEqual(args,['viewport',1080,1920,{bindDisplay:false}]);
  }
  assert.equal(result.previewSurface.handle,55);
  assert.equal(result.sceneSwitch.viewWidth,396);
  assert.equal(result.sceneSwitch.corrected,true);
  clearTimeout(state.pendingTransitionCleanups.get('canvas').timer);
});

test('a failed portrait switch releases the portrait canvas, never the outgoing program', async () => {
  const { ctx, failures, state, calls } = capture();
  state.activeLayoutMode = 1;
  failures.add('ls_layout.SwitchScene');
  const record = op => async (...args) => { calls.push([op, ...args]); };
  const handlers = createSceneRpcHandlers({ ...ctx,
    initMediaSdk: record('init'), elevateMediaProcessPriorities: record('priority'),
    ensureCanvasReady: record('canvas'), ensureHeadlessSharedTextureSurface: record('surface'),
    shouldUseMediaSdkSceneTransition: () => true, flushAllDeferredTransitionScenes: record('flush'),
    ensureCanvasTransitionFilter: record('transition'), applyLayoutCanvasViewport: record('viewport'),
    cleanupDeferredTransitionScene: record('dispose'),
  });
  await assert.rejects(handlers['mediasdk.syncObsScene']({
    width: 720, height: 1280, sceneId: 'scene2', layers: [],
  }), /SwitchScene/);
  assert.equal(state.activeCanvasId, 'canvas');
  assert.equal(state.activeSceneId, 'program');
  assert.deepEqual(calls.filter(([op]) => op === 'dispose'), [['dispose', 'next']]);
  assert.equal(state.visualLayerMap.get('screen').visualId, 'old');
});

test('LIVE repairs missing Program overlays, reapplies order and rejects incomplete output', async () => {
  for (const portrait of [true, false]) {
    const { ctx, state, calls, guard } = capture();
    state.activeLayoutMode = Number(portrait);
    state.isStreaming = false;
    state.visualLayerMap.clear();
    state.activeVisualIds = [];
    const attached = new Set();
    const noop = async () => {};
    let rejectOrder = false;
    const sync = createSceneRpcHandlers({ ...ctx, captureGuard: guard,
      initMediaSdk: noop, elevateMediaProcessPriorities: noop, ensureCanvasReady: noop,
      ensureHeadlessSharedTextureSurface: noop, shouldUseMediaSdkSceneTransition: () => false,
      createVisualForLayer: async l => {
        if (l.id === 'bad') throw new Error('missing file');
        return {visualId:l.id, backend:'ls_image'};
      },
      buildVisualUniAttrForEntry: e => e.layer, recordAppliedVisualUniAttr: noop,
      syncVisualFiltersForEntry: noop, destroyBrowserSource: noop,
      callMediaSdk: async (method, params) => {
        calls.push([method,params]);
        if (method === 'ls_layout.EnumVisuals') return {visualInfos:[...attached].map(visualId => ({visualId}))};
        if (method === 'ls_layout.AddVisuals') params.visualIds.forEach(id => attached.add(id));
        if (method === 'ls_layout.ResetOrder' && rejectOrder) throw new Error('busy');
        return {};
      },
    })['mediasdk.syncObsScene'];
    const scene = {width:portrait?720:1280,height:portrait?1280:720,
      layers:[{id:'base',kind:'image'}, {id:'alert',kind:'text'}]};
    await sync(scene);
    attached.delete('alert');
    calls.length = 0;
    await sync({...scene,prepareLive:true});
    assert.deepEqual(calls.find(([m]) => m === 'ls_layout.AddVisuals')[1].visualIds,['alert']);
    assert.deepEqual(calls.find(([m]) => m === 'ls_layout.ResetOrder')[1].visualIds,['alert','base']);
    rejectOrder = true;
    await assert.rejects(sync({...scene,prepareLive:true}), /Program layer order/);
    rejectOrder = false;
    await assert.rejects(sync({...scene,prepareLive:true,layers:[...scene.layers,
      {id:'bad',name:'Logo',kind:'image'}]}), /Logo: missing file/);
  }
});

test('LIVE telemetry repairs missing and hidden overlays without reading frames or recreating captures', async () => {
  for (const portrait of [false, true]) {
    const {state,ctx,calls,textures} = capture();
    state.activeLayoutMode = Number(portrait);
    state.activeStreamId = 'broadcast';
    textures.old = true;
    Object.assign(state.visualLayerMap.get('overlay'), {kind:'browser', layer:{visible:true}});
    const seen = new Map([['old',true],['alert',true]]);
    const restored = [];
    let reads = 0;
    const guard = createCaptureGuard({...ctx,
      restoreOverlay: async e => { restored.push(e.visualId); seen.set(e.visualId,true); },
      async callMediaSdk(method,params) {
        if (method === 'ls_layout.EnumVisuals') {
          reads++;
          assert.equal(params.canvasInfo.sceneInfo.layoutMode,Number(portrait));
          return {visualInfos:[...seen].map(([visualId,visible]) => ({visualId,visualUniAttr:{visible}}))};
        }
        if (method === 'ls_layout.AddVisuals') {
          assert.deepEqual(params.visualIds,['alert']);
          seen.set('alert',true);
        }
        return ctx.callMediaSdk(method,params);
      },
    });
    await guard.auditProgram(true);
    assert.deepEqual(calls.find(([op]) => op === 'ls_layout.ResetOrder')[1].visualIds,['alert','old']);
    await guard.monitor();
    assert.equal(reads,1);
    seen.delete('alert');
    await guard.auditProgram(true);
    seen.set('alert',false);
    await guard.auditProgram(true);
    assert.deepEqual(restored,['alert','alert']);
    assert.equal(seen.get('alert'), true);
    assert.ok(!calls.some(([op]) => ['ls_canvas.AddLayers','ls_visual.Remove'].includes(op)));
  }
});

test('a stale overlay readback cannot change a new Program scene', async () => {
  const {state,ctx,calls} = capture();
  state.visualLayerMap.get('overlay').kind = 'text';
  const guard = createCaptureGuard({...ctx, callMediaSdk: async op => {
    calls.push([op]);
    state.activeCanvasId = 'switched';
    return {visualInfos:[]};
  }});
  await guard.auditProgram(true);
  assert.deepEqual(calls,[['ls_layout.EnumVisuals']]);
});

test('only an empty, offline fallback canvas may be rebuilt after persistent attachment failures', async () => {
  for (const portrait of [false,true]) {
    const {state,ctx,calls} = capture();
    const noop = async () => {};
    state.isStreaming=false;
    state.usingLayoutScene=false;
    state.visualLayerMap.clear();
    state.activeVisualIds=[];
    const sync = createSceneRpcHandlers({...ctx,
      initMediaSdk:noop, elevateMediaProcessPriorities:noop,
      ensureCanvasReady:async () => { state.activeCanvasId ??= 'new'; },
      ensureHeadlessSharedTextureSurface:noop, shouldUseMediaSdkSceneTransition:()=>false,
      createVisualForLayer:async l => ({visualId:l.id,backend:'ls_image'}),
      buildVisualUniAttrForEntry:e=>e.layer,recordAppliedVisualUniAttr:noop,syncVisualFiltersForEntry:noop,
      destroyBrowserSource:noop,
      async callMediaSdk(method,params) {
        calls.push([method,params]);
        if (method === 'ls_canvas.AddLayers' && params.canvasId === 'canvas') throw new Error('ls_canvas.AddLayers failed');
        return {};
      },
    })['mediasdk.syncObsScene'];
    const result = await sync({width:portrait?720:1280,height:portrait?1280:720,layers:[{id:'logo',kind:'image'}]});
    assert.equal(result.canvasId,'new');
    assert.equal(result.visualCount,1);
    assert.equal(calls.filter(([op]) => op === 'ls_canvas.DestoryCanvas').length,1);
    assert.ok(!calls.some(([op,name])=>op==='event' && name==='bridge.warn'));
  }
});

test('LIVE and recording never destroy a standalone canvas rejected by the SDK', async () => {
  for (const live of [true,false]) {
    const {state,ctx,calls} = capture();
    const noop = async () => {};
    Object.assign(state,{isStreaming:live, isRecording:!live, usingLayoutScene:false, activeVisualIds:[]});
    state.visualLayerMap.clear();
    const sync = createSceneRpcHandlers({...ctx,
      initMediaSdk:noop, elevateMediaProcessPriorities:noop, ensureCanvasReady:noop,
      ensureHeadlessSharedTextureSurface:noop, shouldUseMediaSdkSceneTransition:()=>false,
      createVisualForLayer:async l => ({visualId:l.id,backend:'ls_image'}),
      destroyBrowserSource:noop,
      async callMediaSdk(method,params) {
        calls.push([method,params]);
        if (method === 'ls_canvas.AddLayers') throw new Error('SDK rejected layer');
        return {};
      },
    })['mediasdk.syncObsScene'];
    await assert.rejects(sync({layers:[{id:'title',kind:'text',name:'Title'}]}),/Title: SDK rejected layer/);
    assert.equal(state.activeCanvasId,'canvas');
    assert.ok(!calls.some(([op])=>op==='ls_canvas.DestoryCanvas'));
  }
});

test('healthy overlays use just one metadata query per audit interval without a continuous order reset', async t => {
  t.mock.timers.enable({apis:['Date'],now:10000});
  const {ctx,state,calls}=capture();
  const overlay = state.visualLayerMap.get('overlay');
  overlay.kind = 'alert_box';
  const guard = createCaptureGuard({...ctx, callMediaSdk:async (method,params) => {
    calls.push([method,params]);
    return {visualInfos:[{visualId:'old'},{visualId:'alert',visualUniAttr:{visible:true}}]};
  }});
  for (let i=0;i<24;i++) {
    await guard.auditProgram();
    t.mock.timers.tick(1000);
  }
  assert.deepEqual(calls.map(([op])=>op),Array(3).fill('ls_layout.EnumVisuals'));
  overlay.layer={visible:false};
  await guard.auditProgram();
  assert.equal(calls.length,3);
});

test('setVisualAudio sends schema-accurate settingParam without Track 201 duplication and setMonitorDevice updates output', async t => {
  const createAudioRpcHandlers = require('../app/rpc/audio.js');
  const { createProtoCodec, buildSceneLayerSignature } = require('../app/protocol_core.js');
  const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');

  const sent = [];
  let syncedMonitor = null;
  const state = {
    visualLayerMap: new Map([
      ['cast_1', {
        kind: 'mobile_cast',
        visualId: 'vis_cast',
        sourceId: 'src_cast',
        layer: { id: 'cast_1', kind: 'mobile_cast', payload: { protocol: 3, monitorType: 3 } },
      }],
      ['media_1', {
        kind: 'media',
        visualId: 'vis_media',
        sourceId: 'src_media',
        layer: { id: 'media_1', kind: 'media', mediaPath: 'clip.mp4', mediaVolume: 1, mediaMuted: false, payload: {} },
      }],
    ]),
    audioChannelMap: new Map(),
    rawAudioPeaks: new Map(),
  };
  const handlers = createAudioRpcHandlers({
    state,
    async resolveAndSyncMonitorDevice(deviceId, opts) {
      syncedMonitor = { deviceId, opts };
      return deviceId || 'dev_default';
    },
    async callMediaSdk(method, params) {
      sent.push([method, params]);
      return {};
    },
  });

  const monRes = await handlers['mediasdk.setMonitorDevice']({ deviceId: 'dev_headphones' });
  assert.equal(monRes.updated, true);
  assert.equal(monRes.deviceId, 'dev_headphones');
  assert.deepEqual(syncedMonitor, { deviceId: 'dev_headphones', opts: { force: true } });

  const resCast = await handlers['mediasdk.setVisualAudio']({
    clientId: 'cast_1',
    volume: 0.75,
    muted: true,
    monitorType: 2,
  });
  assert.equal(resCast.updated, true);
  assert.equal(sent[0][0], 'ls_audio.SetAudioUniAttr');
  const attr = sent[0][1].audioUniAttr;
  assert.equal(attr.audioTrack, 1);
  assert.equal(Object.hasOwn(attr, 'audioSubtrack'), false);
  assert.equal(Object.hasOwn(attr, 'audioSubTrack'), false);
  assert.equal(Object.hasOwn(attr, 'audioSetting'), false);
  assert.equal(attr.settingParam.volume, 0.75);
  assert.equal(attr.settingParam.mute, true);
  assert.equal(attr.settingParam.monitorType, 2);
  assert.equal(attr.settingParam.balanceing, 0.5);

  await handlers['mediasdk.setVisualAudio']({
    clientId: 'media_1',
    volume: 0.4,
    muted: false,
    monitorType: 2,
  });
  const mediaEntry = state.visualLayerMap.get('media_1');
  assert.equal(mediaEntry.layer.mediaVolume, 0.4);
  assert.equal(mediaEntry.layer.payload.monitorType, 2);
  assert.equal(mediaEntry.signature, buildSceneLayerSignature(mediaEntry.layer));

  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (protoPath) {
    const codec = createProtoCodec(protoPath);
    const Req = codec.root.lookupType('ls_audio.SetAudioUniAttr.Request');
    const decoded = Req.decode(codec.encodeRpcCall('ls_audio.SetAudioUniAttr', 'a1', sent[0][1]).serializedData);
    assert.equal(decoded.audioId, 'src_cast');
    assert.equal(decoded.audioUniAttr.audioTrack, 1);
    assert.equal(decoded.audioUniAttr.settingParam.monitorType, 2);
    assert.equal(decoded.audioUniAttr.settingParam.mute, true);
  }
});

test('openCapture stores audioCaptureId and releaseCapture passes audioCaptureId to StopAudioCapture', async () => {
  const audioCapture = require('../app/runtime/audio_capture.js');
  const calls = [];
  const state = { mediaSdkReady: true, shuttingDown: false, rawAudioPeaks: new Map([['aud_9', { left: 1, right: 1 }]]) };
  const callMediaSdk = async (method, params) => {
    calls.push([method, params]);
    if (method === 'ls_audio.CreateWASAudio') return { audioId: 'aud_9' };
    if (method === 'ls_audio.StartAudioCapture') return { audioCaptureId: 'cap_77' };
    return {};
  };
  const entry = await audioCapture.openCapture(callMediaSdk, state, {
    ch: { id: 'mic1', kind: 'mic', volume: 1, muted: false, mono: true, balance: 0, monitorType: 1 },
    normKind: 'mic',
    deviceId: 'dev_1',
    device: { id: 'dev_1', name: 'USB Mic' },
    usesDefault: false,
  }, false);
  assert.equal(entry.audioCaptureId, 'cap_77');

  await audioCapture.releaseCapture(callMediaSdk, state, entry);
  const stopCall = calls.find(([m]) => m === 'ls_audio.StopAudioCapture');
  assert.ok(stopCall);
  assert.deepEqual(stopCall[1], { audioCaptureId: 'cap_77' });
  assert.equal(state.rawAudioPeaks.has('aud_9'), false);
});
