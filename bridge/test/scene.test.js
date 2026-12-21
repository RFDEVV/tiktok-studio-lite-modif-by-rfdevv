'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const net = require('node:net');
const os = require('node:os');
const path = require('node:path');
const {
  BLOAT_EXCLUSIONS,
  STREAM_OUTPUT_ACTION,
  STREAM_OUTPUT_CODE,
  DEFAULT_AUDIO_DEVICE_ID,
  isDefaultAudioDeviceId,
  parsePositivePid,
  isSelfStudioWindow,
  filterEnumeratedCaptureWindows,
  mergeCaptureWindows,
  filterEnumeratedAppAudios,
  resolveAudioDeviceForChannel,
  detectDefaultAudioChanges,
  resolveAppAudioTarget,
  normalizeEnumeratedAudioEncoders,
  resolveAudioEncoder,
  resolveVideoEncoder,
  normalizeStartStreamConfig,
  classifyStreamEvent,
  normalizeAudioOptions,
  shouldCaptureGameViaWindowWgc,
  resolveMonitorParamForLayer,
  resolveLiveWindowParam,
  computeWindowClientCrop,
  selectWindowClientCropForCapturedSize,
  normalizeClientCropFromVisualAttr,
  resolveVisualClientCropState,
  buildClientAreaWindowCreateParams,
  resolveLayerWithLiveSourceSize,
  shouldResyncDynamicVisual,
  composeLayerTransformWithClientCrop,
  parseGameTagsResponse,
  buildCreateRoomTopicParams,
  buildBoostCardListQuery,
  normalizeBoostCardListResponse,
  buildConsumeBoostCardPayload,
  normalizeConsumeBoostCardResponse,
  buildAckBoostCardPayload,
  normalizeAckBoostCardResponse,
  buildBoostedUsersQuery,
  normalizeBoostedUsersResponse,
  VISUAL_FILTER_TYPE,
  buildVisualFilterPayload,
  normalizeAudioMonitorType,
  normalizeAecOption,
  buildAudioSettingParam,
  resolveLiveCameraDevice,
  cameraPresetForSize,
  describeCameraCreateFailure,
  buildCameraCreateParam,
  cleanChromiumCameraLabel,
  matchChromiumVideoInputDevice,
  describeChromiumCameraError,
  buildFavCreateParam,
  buildRecordStreamConfig,
  buildCanvasTransitionFilterPayload,
  layoutCanvasId,
  shouldUseMediaSdkSceneTransition,
  analyzeBitmapPixels,
  IM_SOCIAL_ACTION,
  IM_MEMBER_ACTION,
  createWebcastImCodec,
  collectOrderedImageUrls,
  selectPreferredImageUrl,
  isSupportedRawAvatarBuffer,
  buildImFetchUrl,
  buildImWebSocketUrl,
  buildRoomChatPayload,
  createMediaSdkInitializer,
  createProtoCodec,
  dispatchRpcLine,
  verifyPipeHelloLine,
  createAuthenticatedPipeServers,
  validateBrowserSourceUrl,
  isAllowedBrowserNavigationUrl,
  redactUrl,
  redactInlineUrls,
  sanitizeBrowserLayerId,
  clampBrowserSourceDimensions,
  sanitizeBrowserUserAgent,
  isSolidOpaqueWhiteBgra,
  buildSceneLayerSignature,
  browserFrameArtifactFilenames,
  isManagedBrowserFrameFile,
  deleteBrowserFrameFiles,
  cleanupStaleBrowserFrameFiles,
  normalizeConsoleMessageArgs,
  truncateDebugLogBuffer,
  buildBrowserVisibilityOverrideScript,
  orderVisualIdsTopToBottom,
} = require('../app/protocol_core.js');
const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');
const { extractMediasdkProto } = require('../../scripts/extract_mediasdk_proto.js');
const { createMobileCast } = require('../app/runtime/visual_sources.js');

test('an unavailable Bonjour responder stops AirPlay before opening a receiver, not wired iOS', async () => {
  const unavailable = async method => {
    if (method === 'ls_bytelink.BonjourCheck') return { bonjourCheck: false };
    throw new Error('Unexpected receiver creation');
  };
  await assert.rejects(createMobileCast(unavailable, {}, { protocol: 1 }), /requires Bonjour/);
  const wired = await createMobileCast(async (method, request) => {
    assert.equal(method, 'ls_bytelink.Create');
    return request.createParam;
  }, {}, { protocol: 3, castName: 'My phone' });
  assert.equal(wired.name, 'My phone');
  assert.equal(wired.castmateProtocolType, 3);
});

test('ByteLink sends screen casting modes and wired mic settings through the native schema', async t => {
  const proto = ensureProtoJsonPathOrSkip(t);
  if (!proto) return;
  const { root } = createProtoCodec(proto);
  const request = root.lookupType('ls_bytelink.Create.Request');
  const sdk = async (method, data) => {
    if (method === 'ls_bytelink.BonjourCheck') return { bonjourCheck: true };
    assert.equal(method, 'ls_bytelink.Create');
    return request.decode(request.encode(data).finish()).createParam;
  };
  for (const protocol of [0, 1, 2, 3]) {
    const param = await createMobileCast(sdk, { type: 9 }, { protocol, volume: 0, muted: true, openMic: true, micScale: 40 });
    assert.equal(param.castmateProtocolType, protocol);
    assert.equal(param.name, protocol % 2 ? 'TTLiveStudioIOS' : 'TTLiveStudioAndroid');
    assert.equal(param.format, root.lookupEnum('ls_basicenum.VIDEO_PIXEL_FORMAT').values.PIXEL_FORMAT_NV12);
    assert.equal(param.bufferType, root.lookupEnum('ls_bytelink.AV_BUFFER_TYPE').values.AV_BUFFER_MEMORY);
    assert.equal(param.latency, 100);
    assert.equal(Object.hasOwn(param, 'audioSubTrack'), false);
    assert.equal(Object.hasOwn(param, 'fps'), false);
    assert.equal(param.audioSetting.volume, 0);
    assert.equal(param.audioSetting.mute, true);
    assert.equal(param.audioSetting.monitorType, 3);
    assert.equal(param.audioSetting.balanceing, 0.5);
    const options = param.optionConfigs.map(o => [o.castmateOptionType, JSON.parse(o.optionConfig)]);
    assert.deepEqual(options, protocol === 2 ? [[15, {}], [2, { set_audio_source: 3, mic_scale: 40 }]] : [[15, {}]]);
  }
  const pcOnly = await createMobileCast(sdk, { type: 9 }, { protocol: 3, monitorType: 2 });
  assert.equal(pcOnly.audioSetting.monitorType, 2);
  const muted = await createMobileCast(sdk, {}, { protocol: 2, micScale: 50 });
  assert.equal(JSON.parse(muted.optionConfigs[1].optionConfig).mic_scale, 0);
  await assert.rejects(createMobileCast(sdk, {}, { protocol: 4 }), /screen casting mode/);
});

test('parseCastMateEventPayload maps CastMate lifecycle events and device metadata safely', () => {
  const { parseCastMateEventPayload } = require('../app/protocol_core.js');
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 1, protocol: 3, eventCode: 0 }), {
    state: 'streaming', protocol: 3, eventCode: 0,
  });
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 2, protocol: 1, eventCode: 0 }), {
    state: 'connected', protocol: 1, eventCode: 0,
  });
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 3, protocol: 1, eventCode: 0 }), {
    state: 'waiting', protocol: 1, eventCode: 0,
  });
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 4, protocol: 3, eventCode: 0 }), {
    state: 'connected', protocol: 3, eventCode: 0,
  });
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 5, protocol: 3, eventCode: 0 }), {
    state: 'waiting', protocol: 3, eventCode: 0,
  });
  assert.deepEqual(parseCastMateEventPayload({
    castmateEvent: 6,
    protocol: 1,
    eventCode: 308,
    msg: '{"dev_model":"iPhone 13","os_version":"27.0.1"}',
  }), {
    state: 'connected', protocol: 1, eventCode: 308, deviceModel: 'iPhone 13',
  });
  assert.equal(parseCastMateEventPayload({
    castmateEvent: 6,
    protocol: 1,
    eventCode: 308,
    msg: '{not-valid-json',
  }), null);
  // 13030019 (qcast 3s Protocol Video TimeOut) keeps USB session alive -> waiting_video, not fatal error
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 7, protocol: 3, eventCode: 13030019 }), {
    state: 'waiting_video',
    protocol: 3,
    eventCode: 13030019,
    reason: 'wake_phone',
    message: 'Unlock iPhone to start video',
  });
  // User not yet trusted on iPhone -> waiting_video prompt
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 7, protocol: 3, eventCode: 13030053 }), {
    state: 'waiting_video',
    protocol: 3,
    eventCode: 13030053,
    reason: 'trust_phone',
    message: 'Tap Trust on iPhone',
  });
  // Harmless Android USB init events are ignored
  assert.equal(parseCastMateEventPayload({ castmateEvent: 7, protocol: 2, eventCode: 12000001 }), null);
  assert.equal(parseCastMateEventPayload({ castmateEvent: 7, protocol: 2, eventCode: 12000002 }), null);
  // Fast unplug resets to waiting
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 7, protocol: 3, eventCode: 13030051 }), {
    state: 'waiting',
    protocol: 3,
    eventCode: 13030051,
  });
  // Missing USB driver surfaces actionable message without raw numeric code
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 7, protocol: 3, eventCode: 13030008 }), {
    state: 'error',
    protocol: 3,
    eventCode: 13030008,
    reason: 'usb_driver',
    message: 'Install USB driver in Extension Hub, then reconnect phone.',
  });
  assert.deepEqual(parseCastMateEventPayload({ castmateEvent: 7, protocol: 1, eventCode: 1004 }), {
    state: 'error',
    protocol: 1,
    eventCode: 1004,
    reason: 'cast_failed',
    message: 'Reconnect phone to retry.',
  });

  const mcBase = {
    kind: 'mobile_cast',
    sourceKey: 'mobile_cast:3:TTLiveStudioIOS',
    payload: { protocol: 3, castName: 'TTLiveStudioIOS', openMic: false, micScale: 0 },
  };
  assert.notEqual(
    buildSceneLayerSignature(mcBase),
    buildSceneLayerSignature({
      ...mcBase,
      payload: { ...mcBase.payload, reconnectNonce: 1 },
    })
  );
  assert.notEqual(
    buildSceneLayerSignature(mcBase),
    buildSceneLayerSignature({
      ...mcBase,
      payload: { ...mcBase.payload, openMic: true, micScale: 50 },
    })
  );
});

test('mobile rotation uses the live frame size without moving a custom phone overlay', () => {
  const layer = { sourceWidth: 720, sourceHeight: 1280, x: 91, y: 51, width: 300, height: 190 };
  const rotated = resolveLayerWithLiveSourceSize(layer, { backend: 'ls_bytelink', sourceWidth: 1920, sourceHeight: 1080 });
  assert.deepEqual(rotated, { ...layer, sourceWidth: 1920, sourceHeight: 1080 });
  assert.deepEqual(resolveLayerWithLiveSourceSize(rotated, { backend: 'ls_bytelink', sourceWidth: 0, sourceHeight: 0 }), rotated);
});

test('device scan schema resolves minified $ identifiers and rejects missing browser types before writing', t => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-schema-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const bundle = path.join(dir, 'main-bundle.js');
  const out = path.join(dir, 'proto.json');
  const common = `var a={
    ls_base:{nested:{Request:{fields:{}},Event:{fields:{}}}},
    ls_monitor:{nested:{EnumMonitors:{nested:{Request:{fields:{}}}}}},
    ls_source:{nested:{SourceInfo:{fields:{browserInfo:{type:'ls_browser.CreateParam',id:9}}}}}
  };root.addJSON(a);`;
  fs.writeFileSync(bundle, common + `var $b={ls_browser:{nested:{CreateParam:{fields:{deviceId:{type:'sint32',id:3}}}}}};
    root.addJSON( $b );`);
  extractMediasdkProto(bundle, out);
  const codec = createProtoCodec(out);
  const source = codec.root.lookupType('ls_source.SourceInfo');
  const wire = source.encode({ browserInfo: { deviceId: 7 } }).finish();
  assert.equal(source.decode(wire).browserInfo.deviceId, 7);
  const good = fs.readFileSync(out);
  fs.writeFileSync(bundle, common);
  assert.throws(() => extractMediasdkProto(bundle, out), /ls_browser.CreateParam/);
  assert.deepEqual(fs.readFileSync(out), good);
});

test('device enumeration requests encode with the installed MediaSDK schema', t => {
  const proto = ensureProtoJsonPathOrSkip(t);
  if (!proto) return;
  const codec = createProtoCodec(proto);
  for (const method of ['ls_monitor.EnumMonitors', 'ls_game.EnumGames', 'ls_window.EnumWindows',
    'ls_camera.EnumInputs', 'ls_audio.EnumCaptureAudio', 'ls_audio.EnumRenderAudio', 'ls_audio.EnumAppAudio']) {
    const { requestHeader } = codec.encodeRpcCall(method, '1', {});
    assert.equal(codec.root.lookupType('ls_base.Request').decode(requestHeader).name, method);
  }
});

test('device scan and scene sync share one native initialization and can recover from a failed start', async () => {
  let attempts = 0;
  let release;
  const starting = new Promise(resolve => { release = resolve; });
  const init = createMediaSdkInitializer(async () => {
    const n = ++attempts;
    await starting;
    if (n === 1) throw new Error('MediaSDK dispatch failed for ls_config.Initialize');
    return { ready: true, pid: 123 };
  });
  const scan = init();
  const scene = init({width: 1280, height: 720});
  release();
  await Promise.all([assert.rejects(scan, /dispatch failed/),assert.rejects(scene, /dispatch failed/)]);
  assert.equal(attempts, 1);
  const [nextScan, nextScene] = await Promise.all([init(), init()]);
  assert.equal(attempts, 2);
  assert.equal(nextScan.pid, 123);
  assert.deepEqual(nextScene, nextScan);
});

test('display 2 is not silently rebound to display 1 on reorder or disconnect', () => {
  const a = { did: 'primary', index: 1 }, b = { did: 'secondary', index: 0 };
  const saved = { did: 'SECONDARY', index: 1 };
  assert.equal(resolveMonitorParamForLayer(saved, [a,b]), b);
  assert.equal(resolveMonitorParamForLayer({index:0}, [a,b]), b);
  assert.throws(() => resolveMonitorParamForLayer(saved, [a]), /display unavailable/);
  assert.throws(() => resolveMonitorParamForLayer(saved, []), /display unavailable/);
});
test('camera selects a supported mode without inventing a frame rate and falls back to AV_CAPTURE_PRESET when EnumFormats is empty', () => {
  const hd = { size: { x: 1280, y: 720 }, format: 13, rate: 29.97 };
  const slow = { size: { x: 1920, y: 1080 }, format: 6, rate: 5 };
  const layer = { sourceWidth: 1920, sourceHeight: 1080, cameraFps: 60 };
  assert.deepEqual(buildCameraCreateParam(layer, [slow, hd]).videoCapFormat, hd);
  const fallback = buildCameraCreateParam(layer, []);
  assert.equal(fallback.preset, 2); // AV_CAPTURE_PRESET.Resolution1920x1080
  assert.deepEqual(fallback.videoCapFormat, {
    format: 3, // PIXEL_FORMAT_NV12 (format=0 never matches FindMatchingStreamCaps)
    size: { x: 1920, y: 1080 },
    rate: 60,
    minRate: 0,
    maxRate: 60,
  });
});

test('matchChromiumVideoInputDevice matches Iriun Webcam slots, strips USB VID:PID suffixes, and maps MediaFoundation errors', () => {
  const mfDevices = [
    { deviceId: 'hash_c920', label: 'HD Pro Webcam C920 (046d:082d)' },
    { deviceId: 'hash_iriun_1', label: 'Iriun Webcam' },
    { deviceId: 'hash_iriun_2', label: 'Iriun Webcam #2' },
    { deviceId: 'hash_camo', label: 'Camo' },
  ];
  assert.equal(cleanChromiumCameraLabel('HD Pro Webcam C920 (046d:082d)'), 'HD Pro Webcam C920');
  assert.equal(
    matchChromiumVideoInputDevice({ name: 'Iriun Webcam' }, mfDevices)?.deviceId,
    'hash_iriun_1'
  );
  assert.equal(
    matchChromiumVideoInputDevice({ name: 'Iriun Webcam #2' }, mfDevices)?.deviceId,
    'hash_iriun_2'
  );
  assert.equal(
    matchChromiumVideoInputDevice({ name: 'HD Pro Webcam C920' }, mfDevices)?.deviceId,
    'hash_c920'
  );
  assert.equal(
    matchChromiumVideoInputDevice({ name: 'Nonexistent Virtual Cam' }, mfDevices),
    null
  );
  assert.match(describeChromiumCameraError('NotReadableError', 'Iriun Webcam'), /busy/i);
  assert.match(describeChromiumCameraError('NotAllowedError', 'Iriun Webcam'), /Privacy/i);
  assert.match(describeChromiumCameraError('NotFoundError', 'Iriun Webcam'), /Iriun/i);

  // Chromium-backed camera entry (backend='ls_browser', kind='camera') uses negotiated live dimensions
  const resolved = resolveLayerWithLiveSourceSize(
    { kind: 'camera', width: 1280, height: 720, sourceWidth: 1280, sourceHeight: 720 },
    { kind: 'camera', backend: 'ls_browser', method: 'camera_mf', sourceWidth: 1920, sourceHeight: 1080 }
  );
  assert.equal(resolved.sourceWidth, 1920);
  assert.equal(resolved.sourceHeight, 1080);
});

test('camera accepts DirectShow virtual camera VFR modes, inverted min/max intervals, and negative top-down RGB heights', () => {
  const layer = {
    payload: { id: 'vcam_obs', name: 'OBS Virtual Camera' },
    sourceWidth: 1920,
    sourceHeight: 1080,
    cameraFps: 30,
  };
  const vfr = buildCameraCreateParam(layer, [
    { size: { x: 1920, y: 1080 }, format: 3, rate: 0, minRate: 0, maxRate: 0 },
  ]);
  assert.equal(vfr.videoCapFormat.size.x, 1920);
  assert.equal(vfr.videoCapFormat.size.y, 1080);
  assert.equal(vfr.videoCapFormat.rate, 30);
  assert.equal(vfr.videoCapFormat.maxRate, 30);

  const inverted = buildCameraCreateParam(layer, [
    { size: { x: 1280, y: 720 }, format: 6, rate: 30, minRate: 60, maxRate: 15 },
  ]);
  assert.equal(inverted.videoCapFormat.minRate, 15);
  assert.equal(inverted.videoCapFormat.maxRate, 60);
  assert.equal(inverted.videoCapFormat.rate, 30);

  const topDownRgb = buildCameraCreateParam(layer, [
    { size: { x: 1280, y: -720 }, format: 9, rate: 30 },
  ]);
  assert.deepEqual(topDownRgb.videoCapFormat.size, { x: 1280, y: 720 });
});

test('resolveLiveCameraDevice rebinds stale USB monikers and OBS-imported camera names against live EnumInputs', () => {
  const live = [
    { id: '@device:pnp:\\\\?\\usb#vid_046d&pid_082d#port2', name: 'HD Pro Webcam C920' },
    { id: '@device:sw:{860BB310-5D01-11D0-BD3B-00A0C911CE86}\\obs-virtualcam', name: 'OBS Virtual Camera' },
  ];
  // Replugged USB webcam has old port1 moniker id but matching name
  const rebound = resolveLiveCameraDevice(
    { id: '@device:pnp:\\\\?\\usb#vid_046d&pid_082d#port1', name: 'HD Pro Webcam C920', extraIgnored: 123 },
    live
  );
  assert.equal(rebound.id, live[0].id);
  assert.equal(rebound.extraIgnored, undefined);

  // OBS dshow_input video_device_id string without separate name
  const obsImported = resolveLiveCameraDevice(
    { id: 'OBS Virtual Camera:\\\\?\\root#media#0000' },
    live
  );
  assert.equal(obsImported.id, live[1].id);
  assert.equal(cameraPresetForSize(1280, 720), 3);
  assert.match(describeCameraCreateFailure({ reason: 4 }, false), /busy or blocked/i);
  assert.match(describeCameraCreateFailure({ reason: 5 }, true), /not found/i);
});

test('camera honors high frame rates but keeps full resolution when both modes meet the request', () => {
  const full = { size: { x: 1920, y: 1080 }, rate: 30, format: 6 };
  const fast = { size: { x: 1280, y: 720 }, rate: 59.94, format: 13 };
  const layer = { sourceWidth: 1920, sourceHeight: 1080, cameraFps: 60 };
  const selected = buildCameraCreateParam(layer, [full, fast]);
  assert.deepEqual(selected.videoCapFormat, fast);
  assert.equal(selected.limitFps, 59.94);
  assert.deepEqual(buildCameraCreateParam({ ...layer, cameraFps: 30 }, [fast, full]).videoCapFormat, full);
});

test('ls_camera.Create preserves the selected DirectShow device and negotiated video format on the wire', (t) => {
  const proto = ensureProtoJsonPathOrSkip(t);
  if (!proto) return;
  const codec = createProtoCodec(proto);
  const device = { id: 'cam_01', name: 'USB Video' };
  const layer = { payload: device, sourceWidth: 1280, sourceHeight: 720, cameraFps: 30 };
  const mode = { size: { x: 1280, y: 720 }, format: 13, minRate: 15, maxRate: 60 };
  const createParam = buildCameraCreateParam(layer, [mode]);
  const { serializedData } = codec.encodeRpcCall('ls_camera.Create', 'test', { createParam });
  const req = codec.root.lookupType('ls_camera.Create.Request').decode(serializedData);
  assert.equal(req.createParam.videoDevice.id, device.id);
  assert.equal(req.createParam.videoCapFormat.format, 13);
  assert.equal(req.createParam.videoCapFormat.size.x, 1280);
  assert.equal(req.createParam.videoCapFormat.size.y, 720);
  assert.equal(req.createParam.videoCapFormat.rate, 30);

  const fallbackParam = buildCameraCreateParam(
    { payload: device, sourceWidth: 1920, sourceHeight: 1080, cameraFps: 30 },
    []
  );
  const { serializedData: fbBytes } = codec.encodeRpcCall('ls_camera.Create', 'test_fb', {
    createParam: fallbackParam,
  });
  const fbReq = codec.root.lookupType('ls_camera.Create.Request').decode(fbBytes);
  assert.equal(fbReq.createParam.videoDevice.id, device.id);
  assert.equal(fbReq.createParam.preset, 2);
  assert.equal(fbReq.createParam.videoCapFormat.size.x, 1920);
  assert.equal(fbReq.createParam.videoCapFormat.size.y, 1080);
});
test('camera mode changes reopen the device, canvas movement does not', () => {
  const base = { kind: 'camera', sourceKey: 'cam_front', sourceWidth: 1280, sourceHeight: 720, cameraFps: 30 };
  const sig = buildSceneLayerSignature(base);
  assert.notEqual(sig, buildSceneLayerSignature({ ...base, cameraFps: 60 }));
  assert.notEqual(sig, buildSceneLayerSignature({ ...base, sourceWidth: 1920, sourceHeight: 1080 }));
  assert.equal(sig, buildSceneLayerSignature({ ...base, x: 20, width: 640 }));
});

test('shouldCaptureGameViaWindowWgc routes Electron, WebView2, browsers, and forbidGameInject to WGC while preserving real games', () => {
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'Game',
      payload: { executeName: 'msedgewebview2.exe', className: 'Chrome_WidgetWin_1' },
    }),
    true
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'C:\\Users\\App\\Antigravity.exe', className: 'Chrome_WidgetWin_1' },
    }),
    true
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'Discord.exe', className: 'Chrome_WidgetWin_1' },
    }),
    true
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      forbidGameInject: true,
      payload: { executeName: 'VALORANT-Win64-Shipping.exe', className: 'UnrealWindow' },
    }),
    true
  );
  // Riot Vanguard titles route directly to zero-injection WGC even on existing saved layers
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      forbidGameInject: false,
      payload: { executeName: 'VALORANT-Win64-Shipping.exe', className: 'UnrealWindow' },
    }),
    true
  );
  // Standard DX11/DX12 games keep fast native swapchain capture when forbidGameInject is false
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      forbidGameInject: false,
      payload: { executeName: 'eldenring.exe', className: 'ELDEN RING™' },
    }),
    false
  );
});

test('native video size fits mismatched canvases, but preserves user framing and media audio edits', () => {
  for (const [w, h] of [[720, 1280], [1280, 720]]) {
    const layer = { kind: 'media', mediaPath: 'clip.mp4', imagePath: 'old.png',
      sourceWidth: w, sourceHeight: h, width: w, height: h, x: 0, y: 0 };
    const entry = { backend: 'ls_fav', sourceWidth: h, sourceHeight: w };
    const fitted = resolveLayerWithLiveSourceSize(layer, entry);
    assert.equal(fitted.sourceWidth, h);
    assert.equal(fitted.sourceHeight, w);
    assert.equal(fitted.width / fitted.height, h / w);
    assert.equal(fitted.x * 2 + fitted.width, w);
    assert.equal(fitted.y * 2 + fitted.height, h);
    const pip = resolveLayerWithLiveSourceSize({ ...layer, x: 10, y: 15, width: 300, height: 200 }, entry);
    assert.deepEqual([pip.x, pip.y, pip.width, pip.height], [10, 15, 300, 200]);
    assert.equal(buildFavCreateParam(layer).materialParam.path, 'clip.mp4');
    assert.notEqual(buildSceneLayerSignature(layer), buildSceneLayerSignature({ ...layer, mediaMuted: true }));
  }
});

test('Minecraft Java reconnects across SDL/GLFW and Java restarts without picking the launcher or another JVM', () => {
  const saved = { hwnd: '21', pid: '111', executeName: 'javaw.exe', className: 'SDL_app', titleName: 'Minecraft 26.4' };
  const unrelated = [
    { ...saved, pid: '222', titleName: 'Minecraft Launcher' },
    { ...saved, hwnd: '31', pid: '223', titleName: 'Other Java app' },
    { ...saved, hwnd: '32', pid: '224', executeName: 'notes.exe' },
  ];
  assert.equal(resolveLiveWindowParam(saved, unrelated).matchedLive, false);
  const game = { hwnd: '33', pid: '334', executeName: 'C:\\Java\\bin\\java.exe', className: 'GLFW30', titleName: 'Minecraft 1.21 - Multiplayer' };
  const resolved = resolveLiveWindowParam(saved, [...unrelated, game]);
  assert.equal(resolved.windowParam.hwnd, '33');
  assert.equal(resolved.windowParam.pid, '334');
  assert.equal(resolved.reResolved, true);
  assert.equal(resolveLiveWindowParam(saved, [game, { ...game, hwnd: '34', pid: '335' }]).matchedLive, false);
  assert.equal(resolveLiveWindowParam(saved, [{ ...saved, titleName: 'Loading', minimized: true }]).matchedLive, true);
});

test('scrcpy uses the phone renderer, never the folder, console, or a different phone', () => {
  const saved = { hwnd: '20', pid: '40', executeName: 'C:\\tools\\SCRCPY.exe',
    titleName: 'Device A', className: 'SDL_app' };
  const others = [
    { hwnd: '20', pid: 50, executeName: 'explorer.exe', titleName: 'scrcpy', className: 'CabinetWClass' },
    { ...saved, hwnd: '21', pid: 51, className: 'ConsoleWindowClass' },
    { ...saved, hwnd: '22', pid: 52, titleName: 'Device B' },
  ];
  assert.equal(resolveLiveWindowParam(saved, others).matchedLive, false);
  const renderer = { ...saved, hwnd: '23', pid: 53, className: 'SDL3_app', executeName: 'scrcpy.exe' };
  const resolved = resolveLiveWindowParam(saved, [...others, renderer]);
  assert.equal(resolved.windowParam.hwnd, '23');
  assert.equal(shouldCaptureGameViaWindowWgc({ payload: resolved.windowParam }), true);
  const params = buildClientAreaWindowCreateParams(resolved.windowParam, { forceWinrt: false });
  assert.equal(params.windowFallbackParam.forceWinrt, true);
  assert.equal(params.windowFallbackParam.windowParam.compatiable, false);
  assert.equal(params.gameClientWindowParam.forbidGameInject, true);
  assert.equal(resolveLiveWindowParam(saved, [renderer, { ...renderer, hwnd: '24', pid: 54 }]).matchedLive, false);
  assert.equal(buildClientAreaWindowCreateParams(others[0], { forceWinrt: false }).forceWinrt, false);
});

test('Valorant reconnects from the SDK label to the live shipping process, not a launcher or another Unreal game', () => {
  const saved = {
    hwnd: '11', pid: '100', executeName: 'VALORANT.exe', className: 'UnrealWindow',
    titleName: '[VALORANT.exe] VALORANT', showCursor: false,
  };
  const unrelated = [
    { ...saved, pid: '101', titleName: 'VALORANT Launcher' },
    { ...saved, hwnd: '12', executeName: 'RiotClientUx.exe', titleName: 'VALORANT' },
    { ...saved, hwnd: '13', executeName: 'Other-Win64-Shipping.exe', titleName: 'VALORANT' },
  ];
  assert.equal(resolveLiveWindowParam(saved, unrelated).matchedLive, false);
  const game = {
    hwnd: 22, pid: '0', processId: 202, exeName: 'C:\\Games\\VALORANT-Win64-Shipping.exe',
    className: 'UnrealWindow', windowTitle: 'VALORANT  ', showCursor: true, minimized: true,
  };
  const result = resolveLiveWindowParam(saved, [...unrelated, game]);
  assert.equal(result.reResolved, true);
  assert.equal(result.windowParam.hwnd, '22');
  assert.equal(result.windowParam.pid, '202');
  assert.equal(result.windowParam.executeName, game.exeName);
  assert.equal(result.windowParam.titleName, game.windowTitle);
  assert.equal(result.windowParam.showCursor, false);
  assert.equal(result.windowParam.minimized, true);
  assert.equal(resolveLiveWindowParam(result.windowParam, [saved]).matchedLive, true);
});

test('a recycled game handle does not disambiguate two live games, but duplicate SDK and native rows are one target', () => {
  const saved = { hwnd: '11', pid: '100', executeName: 'Arena-Win64-Shipping.exe', titleName: 'Arena', className: 'UnrealWindow' };
  const first = { ...saved, pid: '200' };
  const second = { ...first, hwnd: '22', pid: '300' };
  assert.equal(resolveLiveWindowParam(saved, [first, second]).matchedLive, false);
  const result = resolveLiveWindowParam(saved, [{ ...first, pid: 0 }, first]);
  assert.equal(result.windowParam.pid, '200');
  assert.equal(result.reResolved, true);
  const noOwner = resolveLiveWindowParam(saved, [{ ...second, pid: undefined }]);
  assert.equal(noOwner.windowParam.pid, 0);
});

test('Minecraft Java can recover from a missing executable without treating every JVM or game class as Minecraft', () => {
  const saved = { hwnd: '23', pid: '10', titleName: '[javaw.exe]: Minecraft 1.21', className: 'GLFW30', executeName: 'javaw.exe' };
  const native = { hwnd: '24', processId: 20, titleName: 'Minecraft 26.4 - Singleplayer', className: 'SDL_app', executeName: '' };
  assert.equal(resolveLiveWindowParam(saved, [native]).windowParam.hwnd, '24');
  assert.equal(resolveLiveWindowParam(native, [saved]).windowParam.hwnd, '23');
  assert.equal(resolveLiveWindowParam(saved, [
    { ...native, className: 'Chrome_WidgetWin_1' },
    { ...native, titleName: 'Minecraft Launcher' },
    { ...native, executeName: 'Other.exe' },
  ]).matchedLive, false);
});

test('Minecraft Bedrock follows its UWP frame only with a matching title and retains the live WGC route', () => {
  const saved = { hwnd: '91', pid: '15', executeName: 'Minecraft.Windows.exe', titleName: 'Minecraft', className: 'Windows.UI.Core.CoreWindow' };
  const frame = { hwnd: '92', pid: '16', executeName: 'ApplicationFrameHost.exe', titleName: 'Minecraft', className: 'ApplicationFrameWindow' };
  const result = resolveLiveWindowParam(saved, [frame]);
  assert.equal(result.windowParam.hwnd, '92');
  assert.equal(shouldCaptureGameViaWindowWgc({ payload: result.windowParam }), true);
  assert.equal(resolveLiveWindowParam(frame, [saved]).windowParam.hwnd, '91');
  assert.equal(resolveLiveWindowParam(frame, [{ ...frame, hwnd: '93', titleName: 'Settings' }]).matchedLive, false);
  assert.equal(resolveLiveWindowParam(saved, [{ ...frame, className: 'UnrealWindow' }]).matchedLive, false);
});

test('a closed game HWND reused by a different program is not its replacement', () => {
  const result = resolveLiveWindowParam({ hwnd: '21', executeName: 'game.exe' },
    [{ hwnd: '21', executeName: 'notes.exe' }]);
  assert.equal(result.matchedLive, false);
});

test('resolveLiveWindowParam preserves exact live HWND and re-resolves stale HWNDs across app restarts', () => {
  const liveWindows = [
    {
      hwnd: '991122',
      pid: '4100',
      className: 'Chrome_WidgetWin_1',
      executeName: 'msedgewebview2.exe',
      titleName: '(61) WhatsApp',
      windowSize: { x: 1920, y: 1021 },
    },
    {
      hwnd: '6162614',
      pid: '2420',
      className: 'Chrome_WidgetWin_1',
      executeName: 'Antigravity.exe',
      titleName: 'tiktok-studio-lite - Antigravity',
      windowSize: { x: 1920, y: 1032 },
    },
  ];

  const exact = resolveLiveWindowParam(
    {
      hwnd: '6162614',
      pid: '2420',
      className: 'Chrome_WidgetWin_1',
      executeName: 'Antigravity.exe',
      titleName: 'Old Title',
    },
    liveWindows
  );
  assert.equal(exact.matchedLive, true);
  assert.equal(exact.reResolved, false);
  assert.equal(String(exact.windowParam.hwnd), '6162614');

  const stale = resolveLiveWindowParam(
    {
      hwnd: '592432',
      pid: '18880',
      className: 'Chrome_WidgetWin_1',
      executeName: 'msedgewebview2.exe',
      titleName: '(57) WhatsApp',
    },
    liveWindows
  );
  assert.equal(stale.matchedLive, true);
  assert.equal(stale.reResolved, true);
  assert.equal(String(stale.windowParam.hwnd), '991122');
  assert.equal(String(stale.windowParam.pid), '4100');
});

test('analyzeBitmapPixels rejects pure-black or sub-640px frames and approves real desktop BGRA frames', () => {
  const black1080 = Buffer.alloc(1920 * 1080 * 4, 0);
  for (let i = 3; i < black1080.length; i += 4) {
    black1080[i] = 255;
  }
  const blackStats = analyzeBitmapPixels(black1080, 1920, 1080);
  assert.equal(blackStats.ok, false);
  assert.equal(blackStats.nonBlackRatio, 0);
  assert.equal(blackStats.meanLuma, 0);

  const tinyNonBlack = Buffer.alloc(320 * 180 * 4, 180);
  const tinyStats = analyzeBitmapPixels(tinyNonBlack, 320, 180);
  assert.equal(tinyStats.ok, false);
  assert.ok(tinyStats.nonBlackRatio > 0.9);

  const hdDesktop = Buffer.alloc(1280 * 720 * 4);
  for (let i = 0; i < hdDesktop.length; i += 4) {
    hdDesktop[i] = 48; // B
    hdDesktop[i + 1] = 96; // G
    hdDesktop[i + 2] = 64; // R
    hdDesktop[i + 3] = 255; // A
  }
  const hdStats = analyzeBitmapPixels(hdDesktop, 1280, 720);
  assert.equal(hdStats.ok, true);
  assert.equal(hdStats.width, 1280);
  assert.equal(hdStats.height, 720);
  assert.equal(hdStats.nonBlackRatio, 1);
  assert.ok(hdStats.meanLuma > 80);
});

test('UpdateCanvasLayout, SetMixParameter BT709, and CreateSnapshot / OnSnapshotCompleted round-trip cleanly', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);

  const layoutEnv = codec.encodeRpcCall('ls_layout.UpdateCanvasLayout', 'call_layout', {
    canvasInfo: {
      sceneInfo: { layoutMode: 0, sceneId: 'obs_scene_main' },
      canvasId: '72057594926370583',
    },
    viewRect: { left: 0, top: 0, width: 1920, height: 1080 },
    layoutViewRect: { left: 0, top: 0, width: 1920, height: 1080 },
    outputSize: { x: 1920, y: 1080 },
  });
  const LayoutReq = codec.root.lookupType('ls_layout.UpdateCanvasLayout.Request');
  const decodedLayout = LayoutReq.decode(layoutEnv.serializedData);
  assert.equal(decodedLayout.canvasInfo.canvasId, '72057594926370583');
  assert.equal(decodedLayout.layoutViewRect.width, 1920);
  assert.equal(decodedLayout.layoutViewRect.height, 1080);
  assert.equal(decodedLayout.outputSize.x, 1920);
  assert.equal(decodedLayout.outputSize.y, 1080);

  const mixEnv = codec.encodeRpcCall('ls_layout.SetMixParameter', 'call_mix', {
    videoModelId: 0,
    videoMix: {
      outputSize: { x: 1920, y: 1080 },
      colorConfig: { colorRange: 1, colorSpace: 1 },
      fps: 60,
      pixelFormat: 3,
      focusNv12: false,
    },
  });
  const MixReq = codec.root.lookupType('ls_layout.SetMixParameter.Request');
  const decodedMix = MixReq.decode(mixEnv.serializedData);
  assert.equal(decodedMix.videoMix.colorConfig.colorRange, 1);
  assert.equal(decodedMix.videoMix.colorConfig.colorSpace, 1);

  const snapEnv = codec.encodeRpcCall('ls_snapshot.CreateSnapshot', 'call_snap', {
    requestId: 'snap_1',
    targetType: 2,
    targetId: '72057594926370583',
    filterStage: 2,
    outputFilePath: 'C:\\temp\\verify.png',
    format: 2,
    outputWidth: 1920,
    outputHeight: 1080,
    jpegQuality: 92,
    timeoutMs: 2500,
    notifyFrameCaptured: false,
  });
  const SnapReq = codec.root.lookupType('ls_snapshot.CreateSnapshot.Request');
  const decodedSnapReq = SnapReq.decode(snapEnv.serializedData);
  assert.equal(decodedSnapReq.requestId, 'snap_1');
  assert.equal(decodedSnapReq.targetType, 2);
  assert.equal(decodedSnapReq.format, 2);
  assert.equal(decodedSnapReq.outputWidth, 1920);
  assert.equal(decodedSnapReq.outputHeight, 1080);

  const SnapEvt = codec.root.lookupType('ls_state.Callback.Snapshot.OnSnapshotCompleted');
  const evtBuf = Buffer.from(
    SnapEvt.encode(
      SnapEvt.create({
        requestId: 'snap_1',
        snapshotId: 'sdk_snap_42',
        result: 1,
        errorCode: 0,
        failedStage: 0,
        outputFilePath: 'C:\\temp\\verify.png',
        width: 1920,
        height: 1080,
        format: 2,
        fileSize: 451234,
      })
    ).finish()
  );
  const decodedSnapEvt = codec.decodeEventPayload(
    'ls_state.Callback.Snapshot.OnSnapshotCompleted',
    evtBuf
  );
  assert.equal(decodedSnapEvt.requestId, 'snap_1');
  assert.equal(decodedSnapEvt.result, 1);
  assert.equal(decodedSnapEvt.width, 1920);
  assert.equal(decodedSnapEvt.height, 1080);
});

test('client-area window capture routes Minecraft Java/Bedrock to game hook, computes DWM client insets, and composes Fit/Fill crops', (t) => {
  // Minecraft Java (OpenGL via javaw.exe) & Bedrock (UWP Minecraft.Windows.exe) stay on ls_game hook first
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'javaw.exe', className: 'GLFW30' },
    }),
    false
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'Minecraft.Windows.exe', className: 'ApplicationFrameWindow' },
    }),
    false
  );
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'Minecraft.Windows.exe', className: 'Windows.UI.Core.CoreWindow' },
    }),
    false
  );
  // Generic ApplicationFrameHost desktop apps still route to WGC
  assert.equal(
    shouldCaptureGameViaWindowWgc({
      kind: 'game',
      payload: { executeName: 'ApplicationFrameHost.exe', className: 'ApplicationFrameWindow' },
    }),
    true
  );

  // DWM extended frame bounds (986x693) vs client screen rect (984x661) -> exact [1, 31, 1, 1] crop
  const dwmCrop = computeWindowClientCrop(
    { left: 107, top: 80, right: 1093, bottom: 773 },
    { left: 108, top: 111, right: 1092, bottom: 772 },
    false
  );
  assert.deepEqual(dwmCrop, {
    valid: true,
    frameWidth: 986,
    frameHeight: 693,
    clientWidth: 984,
    clientHeight: 661,
    insetLeft: 1,
    insetTop: 31,
    insetRight: 1,
    insetBottom: 1,
  });

  const winCrop = computeWindowClientCrop(
    { left: 100, top: 80, right: 1100, bottom: 780 },
    { left: 108, top: 111, right: 1092, bottom: 772 },
    false
  );
  assert.equal(winCrop.insetLeft, 8);
  assert.equal(winCrop.insetTop, 31);
  assert.equal(winCrop.clientWidth, 984);
  assert.equal(winCrop.clientHeight, 661);

  // Prevent double-cropping if capture backend already delivered a 984x661 client-only frame
  const alreadyClient = selectWindowClientCropForCapturedSize(dwmCrop, winCrop, 984, 661);
  assert.equal(alreadyClient.insetTop, 0);
  assert.equal(alreadyClient.clientWidth, 984);
  assert.equal(alreadyClient.clientHeight, 661);

  // When WGC delivers 986x693 DWM frame, select dwmCrop; when 1000x700 WinRect, select winCrop
  assert.equal(selectWindowClientCropForCapturedSize(dwmCrop, winCrop, 986, 693).insetLeft, 1);
  assert.equal(selectWindowClientCropForCapturedSize(dwmCrop, winCrop, 1000, 700).insetLeft, 8);

  // normalizeClientCropFromVisualAttr parses MediaSDK ApplyGameWindowClientClip output
  const fromAttr = normalizeClientCropFromVisualAttr({
    size: { x: 986, y: 693 },
    transform: { clip: { x: 1, y: 31, z: 1, w: 1 } },
  });
  assert.equal(fromAttr.valid, true);
  assert.equal(fromAttr.clientWidth, 984);
  assert.equal(fromAttr.clientHeight, 661);

  // Compose client insets + Fill symmetric vertical crop (53.75px top/bottom on 984x661 client area)
  const fillAttr = composeLayerTransformWithClientCrop(
    {
      kind: 'window',
      x: 0,
      y: 0,
      width: 1920,
      height: 1080,
      sourceWidth: 984,
      sourceHeight: 661,
      cropLeft: 0,
      cropTop: 53.75,
      cropRight: 0,
      cropBottom: 53.75,
      visible: true,
    },
    1920,
    1080,
    60,
    2,
    dwmCrop
  );
  assert.deepEqual(fillAttr.size, { x: 986, y: 693 });
  assert.deepEqual(fillAttr.prepareClip, { x: 0, y: 0, z: 0, w: 0 });
  assert.deepEqual(fillAttr.transform.clip, { x: 1, y: 84.75, z: 1, w: 54.75 });
  assert.ok(Math.abs(fillAttr.transform.scale.x - 1920 / 984) < 1e-6);
  assert.ok(Math.abs(fillAttr.transform.scale.y - 1080 / 553.5) < 1e-6);

  // Client-area window create params round-trip through ls_game.Create (forbidGameInject=true)
  const params = buildClientAreaWindowCreateParams(
    { hwnd: '1640724', pid: '21832', executeName: 'Notepad.exe', titleName: 'Untitled' },
    { showCursor: false, forceWinrt: true, fps: 60 }
  );
  assert.equal(params.gameClientWindowParam.forbidGameInject, true);
  assert.equal(params.gameClientWindowParam.implVersion, 2);
  assert.equal(params.windowParam.compatiable, false);

  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const gameEnv = codec.encodeRpcCall('ls_game.Create', 'call_game_client', {
    visualUniAttr: fillAttr,
    createParam: params.gameClientWindowParam,
  });
  const GameCreateReq = codec.root.lookupType('ls_game.Create.Request');
  const decodedGame = GameCreateReq.decode(gameEnv.serializedData);
  assert.equal(decodedGame.createParam.forbidGameInject, true);
  assert.equal(decodedGame.createParam.implVersion, 2);
  assert.equal(decodedGame.visualUniAttr.transform.clip.y, 84.75);
  assert.deepEqual(
    {
      x: decodedGame.visualUniAttr.prepareClip.x,
      y: decodedGame.visualUniAttr.prepareClip.y,
      z: decodedGame.visualUniAttr.prepareClip.z,
      w: decodedGame.visualUniAttr.prepareClip.w,
    },
    { x: 0, y: 0, z: 0, w: 0 }
  );
});

test('scrcpy WGC first frame keeps the full phone image despite stale title-bar insets', () => {
  const dwmCrop = computeWindowClientCrop(
    { left: 119, top: 54, right: 481, bottom: 726 },
    { left: 120, top: 85, right: 480, bottom: 725 },
    false
  );
  // scrcpy 5.1 D3D11: the SDK reports a 360x640 texture AND a 31px title bar.
  for (const size of [{ x: 360, y: 640 }, { x: 362, y: 672 }]) {
    const first = {
      backend: 'ls_game_client_wgc', hwnd: '42', isVisualReady: true,
      visualAttr: { size, transform: { clip: { x: 1, y: 31, z: 1, w: 1 } } },
    };
    const probe = resolveVisualClientCropState(first);
    assert.equal(probe.needsWin32Query, true);
    const win32Crop = selectWindowClientCropForCapturedSize(
      dwmCrop, null, probe.capturedWidth, probe.capturedHeight
    );
    const result = resolveVisualClientCropState({ ...first, win32Queried: true, win32Crop });
    assert.deepEqual([result.sourceWidth, result.sourceHeight], [360, 640]);
    assert.equal(result.clientCrop.insetTop, size.y === 640 ? 0 : 31);
    const next = resolveVisualClientCropState({
      ...first, customUniAttrApplied: true,
      previousClientCrop: result.clientCrop, previousFrameKey: result.frameKey,
    });
    assert.equal(next.needsWin32Query, false);
    assert.equal(next.sourceHeight, 640);
    if (size.y === 672) {
      const unavailable = resolveVisualClientCropState({ ...first, win32Queried: true });
      assert.equal(unavailable.clientCrop.insetTop, 31);
    }
  }
});

test('resolveVisualClientCropState stays idempotent across repeated syncs with Fill/user crop on window and game-hook layers', () => {
  const dwmWin32Crop = computeWindowClientCrop(
    { left: 107, top: 80, right: 1093, bottom: 773 },
    { left: 108, top: 111, right: 1092, bottom: 772 },
    false
  );
  assert.equal(dwmWin32Crop.clientWidth, 984);
  assert.equal(dwmWin32Crop.clientHeight, 661);

  const fillLayer = {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
    sourceWidth: 984,
    sourceHeight: 661,
    cropLeft: 0,
    cropTop: 53.75,
    cropRight: 0,
    cropBottom: 53.75,
  };

  // --- 1. Client-area WGC window layer: Sync 1 -> Fill -> Sync 2 -> Sync 3 ---
  // Sync 1 (untouched visual before first SetVisualUniAttr, not yet ready)
  const wSync1Probe = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: false,
    isVisualReady: false,
    visualAttr: { size: { x: 984, y: 661 }, transform: { clip: { x: 0, y: 0, z: 0, w: 0 } } },
    windowSize: { x: 984, y: 661 },
    hwnd: '19007500',
  });
  assert.equal(wSync1Probe.needsWin32Query, true);
  assert.equal(wSync1Probe.capturedWidth, 0);
  assert.equal(wSync1Probe.capturedHeight, 0);

  const wSync1 = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: false,
    isVisualReady: false,
    visualAttr: { size: { x: 984, y: 661 }, transform: { clip: { x: 0, y: 0, z: 0, w: 0 } } },
    windowSize: { x: 984, y: 661 },
    hwnd: '19007500',
    win32Crop: dwmWin32Crop,
    win32Queried: true,
  });
  assert.equal(wSync1.sourceWidth, 984);
  assert.equal(wSync1.sourceHeight, 661);
  assert.deepEqual(
    [
      wSync1.clientCrop.insetLeft,
      wSync1.clientCrop.insetTop,
      wSync1.clientCrop.insetRight,
      wSync1.clientCrop.insetBottom,
    ],
    [1, 31, 1, 1]
  );

  // Apply Fill SetVisualUniAttr -> MediaSDK now stores OUR composed clip [1, 84.75, 1, 54.75]
  const appliedFillAttr = composeLayerTransformWithClientCrop(
    fillLayer,
    1920,
    1080,
    60,
    2,
    wSync1.clientCrop
  );
  assert.deepEqual(appliedFillAttr.transform.clip, { x: 1, y: 84.75, z: 1, w: 54.75 });

  // Sync 2 & Sync 3 (both while !isVisualReady and once isVisualReady=true): GetVisualUniAttr
  // returns OUR composed clip [1, 84.75, 1, 54.75], yet clientCrop & sourceHeight must NOT shrink.
  let prevCrop = wSync1.clientCrop;
  let prevKey = wSync1.frameKey;
  for (const readyState of [false, true, true]) {
    let next = resolveVisualClientCropState({
      backend: 'ls_game_client_wgc',
      customUniAttrApplied: true,
      isVisualReady: readyState,
      visualAttr: appliedFillAttr,
      eventReadySize: readyState ? { x: 986, y: 693 } : null,
      windowSize: { x: 984, y: 661 },
      previousClientCrop: prevCrop,
      previousFrameKey: prevKey,
      hwnd: '19007500',
    });
    if (next.needsWin32Query) {
      next = resolveVisualClientCropState({
        backend: 'ls_game_client_wgc',
        customUniAttrApplied: true,
        isVisualReady: readyState,
        visualAttr: appliedFillAttr,
        eventReadySize: readyState ? { x: 986, y: 693 } : null,
        windowSize: { x: 984, y: 661 },
        previousClientCrop: prevCrop,
        previousFrameKey: prevKey,
        hwnd: '19007500',
        win32Crop: dwmWin32Crop,
        win32Queried: true,
      });
    }
    assert.equal(next.sourceWidth, 984);
    assert.equal(next.sourceHeight, 661);
    const recomposed = composeLayerTransformWithClientCrop(
      fillLayer,
      1920,
      1080,
      60,
      2,
      next.clientCrop
    );
    assert.deepEqual(recomposed.transform.clip, { x: 1, y: 84.75, z: 1, w: 54.75 });
    prevCrop = next.clientCrop;
    prevKey = next.frameKey;
  }

  // Window resize after customUniAttrApplied=true invalidates frameKey and re-queries Win32 insets
  const resizedCrop = computeWindowClientCrop(
    { left: 50, top: 50, right: 1252, bottom: 882 },
    { left: 51, top: 81, right: 1251, bottom: 881 },
    false
  );
  const wResizedProbe = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: { ...appliedFillAttr, size: { x: 1202, y: 832 } },
    eventReadySize: { x: 1202, y: 832 },
    windowSize: { x: 1200, y: 800 },
    previousClientCrop: prevCrop,
    previousFrameKey: prevKey,
    hwnd: '19007500',
  });
  assert.equal(wResizedProbe.needsWin32Query, true);
  const wResized = resolveVisualClientCropState({
    backend: 'ls_game_client_wgc',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: { ...appliedFillAttr, size: { x: 1202, y: 832 } },
    eventReadySize: { x: 1202, y: 832 },
    windowSize: { x: 1200, y: 800 },
    previousClientCrop: prevCrop,
    previousFrameKey: prevKey,
    hwnd: '19007500',
    win32Crop: resizedCrop,
    win32Queried: true,
  });
  assert.equal(wResized.sourceWidth, 1200);
  assert.equal(wResized.sourceHeight, 800);
  assert.equal(wResized.clientCrop.insetTop, 31);

  // --- 2. Hooked game layer (ls_game) with active Fill crop: Sync 1 -> Sync 2 -> Sync 3 ---
  const gameFillLayer = {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
    sourceWidth: 1280,
    sourceHeight: 720,
    cropLeft: 0,
    cropTop: 53.75,
    cropRight: 0,
    cropBottom: 53.75,
  };
  const gSync1 = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: false,
    isVisualReady: true,
    visualAttr: { size: { x: 1280, y: 720 }, transform: { clip: { x: 0, y: 0, z: 0, w: 0 } } },
    eventReadySize: { x: 1280, y: 720 },
    windowSize: { x: 1280, y: 720 },
    hwnd: '424242',
  });
  assert.equal(gSync1.clientCrop, null);
  assert.equal(gSync1.sourceWidth, 1280);
  assert.equal(gSync1.sourceHeight, 720);

  const gameAppliedAttr = composeLayerTransformWithClientCrop(
    gameFillLayer,
    1920,
    1080,
    60,
    2,
    gSync1.clientCrop
  );
  assert.deepEqual(gameAppliedAttr.transform.clip, { x: 0, y: 53.75, z: 0, w: 53.75 });

  // Sync 2 & Sync 3 on hooked game: GetVisualUniAttr echoes our Fill clip [0, 53.75, 0, 53.75];
  // must NEVER misinterpret it as MediaSDK window fallback insets or shrink 720 -> 612 -> 504.
  for (let i = 0; i < 2; i += 1) {
    const gNext = resolveVisualClientCropState({
      backend: 'ls_game',
      customUniAttrApplied: true,
      isVisualReady: true,
      visualAttr: gameAppliedAttr,
      eventReadySize: { x: 1280, y: 720 },
      windowSize: { x: 1280, y: 720 },
      previousClientCrop: null,
      previousFrameKey: gSync1.frameKey,
      hwnd: '424242',
    });
    assert.equal(gNext.clientCrop, null);
    assert.equal(gNext.sourceWidth, 1280);
    assert.equal(gNext.sourceHeight, 720);
    const gRecomposed = composeLayerTransformWithClientCrop(
      gameFillLayer,
      1920,
      1080,
      60,
      2,
      gNext.clientCrop
    );
    assert.deepEqual(gRecomposed.transform.clip, { x: 0, y: 53.75, z: 0, w: 53.75 });
  }

  // If MediaSDK fires OnVisualCaptureTypeChangeEvent(type=2 CAPTURE_TYPE_WGC) on an ls_game layer
  // after customUniAttrApplied=true, it requests Win32 insets instead of reading composed clip.
  const gNativeFallbackProbe = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: appliedFillAttr,
    eventReadySize: { x: 986, y: 693 },
    windowSize: { x: 984, y: 661 },
    previousClientCrop: null,
    previousFrameKey: '',
    hwnd: '19007500',
    captureType: 2, // CAPTURE_TYPE_WGC
  });
  assert.equal(gNativeFallbackProbe.needsWin32Query, true);
  const gNativeFallback = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: appliedFillAttr,
    eventReadySize: { x: 986, y: 693 },
    windowSize: { x: 984, y: 661 },
    previousClientCrop: null,
    previousFrameKey: '',
    hwnd: '19007500',
    captureType: 2,
    win32Crop: dwmWin32Crop,
    win32Queried: true,
  });
  assert.equal(gNativeFallback.sourceWidth, 984);
  assert.equal(gNativeFallback.sourceHeight, 661);
  assert.equal(gNativeFallback.clientCrop.insetTop, 31);
});

test('buildVisualFilterPayload encodes Chroma Key, Color Correction, Sharpen, Corner, Border, and LUT into real MediaSDK protos', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const Req = codec.root.lookupType('ls_visualfilter.Create.Request');

  const ck = buildVisualFilterPayload({
    kind: 'chroma_key',
    enabled: true,
    color: 0x00ff00,
    similarity: 42,
    smoothness: 12,
    spill: 15,
    opacity: 95,
  });
  assert.equal(ck.filterType, VISUAL_FILTER_TYPE.VISUAL_FILTER_CHROMA_KEY);
  const decodedCk = Req.decode(codec.encodeRpcCall('ls_visualfilter.Create', 'f1', ck).serializedData);
  assert.equal(decodedCk.filterType, 5);
  assert.equal(decodedCk.visualFilter.chromaKeyFilter.color, 0x00ff00);
  assert.equal(decodedCk.visualFilter.chromaKeyFilter.similarity, 42);
  const black = buildVisualFilterPayload({ kind: 'chroma_key', color: 0 });
  const decodedBlack = Req.decode(codec.encodeRpcCall('ls_visualfilter.Create', 'black', black).serializedData);
  assert.equal(decodedBlack.visualFilter.chromaKeyFilter.color, 0);

  const cc = buildVisualFilterPayload({
    kind: 'color_correction',
    enabled: true,
    brightness: 10,
    contrast: 15,
    saturation: -100,
    hueShift: 30,
    opacity: 80,
  });
  const decodedCc = Req.decode(codec.encodeRpcCall('ls_visualfilter.Create', 'f2', cc).serializedData);
  assert.equal(decodedCc.filterType, 4);
  assert.equal(decodedCc.visualFilter.colorAdjustFilter.saturation, -100);
  assert.equal(decodedCc.visualFilter.colorAdjustFilter.opacity, 80);

  const sharp = buildVisualFilterPayload({ kind: 'sharpen', enabled: true, sharpness: 0.35 });
  const decodedSharp = Req.decode(codec.encodeRpcCall('ls_visualfilter.Create', 'f3', sharp).serializedData);
  assert.equal(decodedSharp.filterType, 8);
  assert.ok(Math.abs(decodedSharp.visualFilter.sharpnessFilter.sharpness - 0.35) < 1e-5);

  const corner = buildVisualFilterPayload({ kind: 'rounded_corners', enabled: true, radius: 32 });
  assert.equal(corner.filterType, 1);
  assert.equal(corner.visualFilter.cornerFilter.cornerInfo.left, 32);

  const border = buildVisualFilterPayload({ kind: 'border', enabled: true, color: 0xe11d48, width: 6, opacity: 100 });
  assert.equal(border.filterType, 2);
  assert.equal(border.visualFilter.edgeFilter.edgeWidth, 6);

  assert.equal(buildVisualFilterPayload({ kind: 'apply_lut', filePath: '' }), null);
  const lut = buildVisualFilterPayload({ kind: 'apply_lut', filePath: 'C:\\luts\\film.cube', amount: 0.75 });
  assert.equal(lut.filterType, 7);
  assert.equal(lut.visualFilter.colorLutFilter.amount, 0.75);
});

test('filterEnumeratedCaptureWindows excludes TikTok LIVE Studio Lite self windows from Game and Window capture', () => {
  const raw = [
    { hwnd: '101', titleName: 'TikTok LIVE Studio Lite', executeName: 'tiktok-studio-lite.exe' },
    { hwnd: '102', titleName: 'TikTok Studio Lite', executeName: 'C:\\app\\tiktok-studio-lite.running.120000.exe' },
    { hwnd: '103', titleName: 'Hidden Host', executeName: 'TikTok LIVE Studio.exe' },
    { hwnd: '104', titleName: 'Media Helper', executeName: 'MediaSDK_Server.exe' },
    { hwnd: '105', titleName: '   ', executeName: 'javaw.exe' },
    { hwnd: '106', titleName: 'Minecraft 1.21.4', executeName: 'javaw.exe' },
  ];
  assert.equal(isSelfStudioWindow(raw[0]), true);
  assert.equal(isSelfStudioWindow(raw[5]), false);
  const filtered = filterEnumeratedCaptureWindows(raw);
  assert.equal(filtered.length, 1);
  assert.equal(filtered[0].titleName, 'Minecraft 1.21.4');

  const merged = mergeCaptureWindows(
    [{ hwnd: '106', titleName: 'Minecraft 1.21.4', executeName: 'javaw.exe' }],
    [
      { hwnd: '106', titleName: 'Minecraft 1.21.4', executeName: 'javaw.exe' },
      { hwnd: '201', titleName: 'Discord', executeName: 'Discord.exe' },
      { hwnd: '202', titleName: 'Program Manager', executeName: 'explorer.exe' },
      { hwnd: '101', titleName: 'TikTok LIVE Studio Lite', executeName: 'tiktok-studio-lite.exe' },
    ]
  );
  assert.equal(merged.length, 2);
  assert.equal(merged[0].titleName, 'Minecraft 1.21.4');
  assert.equal(merged[1].titleName, 'Discord');
});

test('dynamic game resize 854x480 -> 1920x1009 supersedes stale OnVisualReadyEvent size and recomputes scale instead of quarter-cropping', () => {
  // Reproduces real live session bug: Minecraft starts at 854x480, then maximizes to 1920x1009
  // after OpenGL GPU hook attaches (captureType=4). Live visualAttr.size must win over stale
  // startup eventReadySize=854x480 so scale drops from 1.50x to 0.667x cleanly.
  const staleWindowCrop = {
    valid: true,
    frameWidth: 854,
    frameHeight: 480,
    clientWidth: 851,
    clientHeight: 448,
    insetLeft: 1,
    insetTop: 31,
    insetRight: 2,
    insetBottom: 0,
  };

  assert.equal(
    shouldResyncDynamicVisual({
      liveWidth: 1920,
      liveHeight: 1009,
      appliedRawWidth: 854,
      appliedRawHeight: 480,
    }),
    true
  );
  assert.equal(
    shouldResyncDynamicVisual({
      liveWidth: 1920,
      liveHeight: 1009,
      appliedRawWidth: 1920,
      appliedRawHeight: 1009,
    }),
    false
  );
  assert.equal(
    shouldResyncDynamicVisual({
      liveWidth: 854,
      liveHeight: 480,
      appliedRawWidth: 854,
      appliedRawHeight: 480,
      captureType: 4,
      appliedCaptureType: 2,
    }),
    true
  );

  const resolved = resolveVisualClientCropState({
    backend: 'ls_game',
    customUniAttrApplied: true,
    isVisualReady: true,
    visualAttr: { size: { x: 1920, y: 1009 } },
    eventReadySize: { x: 854, y: 480 }, // stale startup size
    eventTransformSize: { x: 1920, y: 1009 },
    windowSize: { x: 854, y: 480 },
    previousClientCrop: staleWindowCrop,
    previousFrameKey: '123:854x480:854x480',
    hwnd: '123',
    captureType: 4, // CAPTURE_TYPE_GAME_INJECT_TEXTURE
  });

  assert.equal(resolved.clientCrop, null);
  assert.equal(resolved.sourceWidth, 1920);
  assert.equal(resolved.sourceHeight, 1009);

  // Even if entry.layer still carries stale 854x480 from Rust, resolveLayerWithLiveSourceSize
  // uses entry.sourceWidth/sourceHeight so scale_x immediately becomes 1280/1920 = 0.6667!
  const staleLayer = {
    x: 0,
    y: 0,
    width: 1280,
    height: 720,
    sourceWidth: 854,
    sourceHeight: 480,
  };
  const liveLayer = resolveLayerWithLiveSourceSize(staleLayer, {
    backend: 'ls_game',
    sourceWidth: resolved.sourceWidth,
    sourceHeight: resolved.sourceHeight,
  });
  const uniAttr = composeLayerTransformWithClientCrop(liveLayer, 1280, 720, 30, 2, resolved.clientCrop);
  assert.equal(uniAttr.size.x, 1920);
  assert.equal(uniAttr.size.y, 1009);
  assert.ok(Math.abs(uniAttr.transform.scale.x - 1280 / 1920) < 1e-4);
  assert.ok(Math.abs(uniAttr.transform.scale.y - 720 / 1009) < 1e-4);
  assert.deepEqual(uniAttr.transform.clip, { x: 0, y: 0, z: 0, w: 0 });
});

test('layout canvas preserves 64-bit IDs and never routes portrait to the empty landscape slot', () => {
  const id = '72057596977692872';
  assert.equal(layoutCanvasId({ canvasIds: ['0', id] }, 1), id);
  assert.equal(layoutCanvasId({ canvasIds: [id, '0'] }, 0), id);
  assert.equal(layoutCanvasId({ canvasIds: [id, '0'] }, 1), null);
  assert.equal(layoutCanvasId({ canvasIds: ['0', id] }, 0), null);
  assert.equal(layoutCanvasId({ canvasIds: [id] }, 1), null);
});

test('shouldUseMediaSdkSceneTransition activates dual-scene SwitchScene transitions only on real cross-scene non-cut switches', (t) => {
  const base = {
    fromClientSceneId: 'scene_1',
    toClientSceneId: 'scene_2',
    fromLayoutMode: 0,
    toLayoutMode: 0,
    usingLayoutScene: true,
    hasActiveCanvas: true,
    transition: { kind: 'fade', durationMs: 350, direction: 0, color: 0 },
  };
  assert.equal(shouldUseMediaSdkSceneTransition(base), true);
  assert.equal(
    shouldUseMediaSdkSceneTransition({
      ...base,
      transition: { kind: 'slide', durationMs: 400, direction: 1, color: 0 },
    }),
    true
  );
  assert.equal(
    shouldUseMediaSdkSceneTransition({
      ...base,
      transition: { kind: 'fade_to_color', durationMs: 500, direction: 0, color: 0x112233 },
    }),
    true
  );
  // Same scene edit must stay in-place without triggering a scene transition
  assert.equal(
    shouldUseMediaSdkSceneTransition({ ...base, toClientSceneId: 'scene_1' }),
    false
  );
  // Cut transition switches in-place
  assert.equal(
    shouldUseMediaSdkSceneTransition({
      ...base,
      transition: { kind: 'cut', durationMs: 300, direction: 0, color: 0 },
    }),
    false
  );
  // Orientation change recreates canvas cleanly instead of cross-orientation transition
  assert.equal(
    shouldUseMediaSdkSceneTransition({ ...base, toLayoutMode: 1 }),
    false
  );

  // Verify OnTransitionFinishedEvent protobuf decodes cleanly against real MediaSDK schema
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const EvtType = codec.root.lookupType('ls_state.Callback.Canvas.OnTransitionFinishedEvent');
  const buf = Buffer.from(
    EvtType.encode(
      EvtType.create({ transitionId: 'tr_9', oldCanvasId: 'canvas_old_1' })
    ).finish()
  );
  const decoded = codec.decodeEventPayload(
    'ls_state.Callback.Canvas.OnTransitionFinishedEvent',
    buf
  );
  assert.equal(decoded.transitionId, 'tr_9');
  assert.equal(decoded.oldCanvasId, 'canvas_old_1');
});

test('orderVisualIdsTopToBottom reverses bottom-to-top OBS layers for MediaSDK ResetOrder', () => {
  const bottomToTop = ['game_capture_bottom', 'display_capture_top'];
  const topToBottom = orderVisualIdsTopToBottom(bottomToTop);
  assert.deepEqual(topToBottom, ['display_capture_top', 'game_capture_bottom']);
  assert.deepEqual(bottomToTop, ['game_capture_bottom', 'display_capture_top']);
});

test('a scan without camera support skips DirectShow but keeps display and audio discovery', async () => {
  const calls = [];
  const scan = require('../app/rpc/scene.js')({
    initMediaSdk: async () => {},
    callMediaSdk: async method => {
      calls.push(method);
      return { devices: ['camera'], monitorParam: ['display'] };
    },
    enumerateMediaEncoders: async () => ({}),
    filterEnumeratedAppAudios, mergeCaptureWindows, state: {},
    fs: { existsSync: () => false }, path,
  })['mediasdk.listSources'];
  const result = await scan({includeCameras: false});
  assert.deepEqual(result.monitors, ['display']);
  assert.deepEqual(result.cameras, []);
  assert.ok(calls.includes('ls_audio.EnumCaptureAudio'));
  assert.ok(!calls.includes('ls_camera.EnumInputs'));
  assert.deepEqual((await scan({includeCameras:true})).cameras, ['camera']);
  assert.deepEqual((await scan()).cameras, ['camera']);
});

test('media edge crop changes SDK clip without rescaling or reopening playback', () => {
  const base = { kind: 'media', mediaPath: 'clip.mp4', sourceWidth: 1920, sourceHeight: 1080,
    x: 10, y: 15, width: 960, height: 540 };
  const crop = { ...base, cropLeft: 160, cropTop: 40, x: 90, y: 35, width: 880, height: 520 };
  const transform = layer => composeLayerTransformWithClientCrop(layer, 1920, 1080, 60, 4).transform;
  assert.deepEqual(transform(crop).scale, transform(base).scale);
  assert.deepEqual(transform(crop).clip, { x: 160, y: 40, z: 0, w: 0 });
  assert.deepEqual(transform(crop).translate, { x: 90, y: 35 });
  assert.equal(buildSceneLayerSignature(crop), buildSceneLayerSignature(base));
});

test('createMobileCast waits for USB mux settle window after wired teardown without delaying wireless AirPlay', async () => {
  const recentDestroy = Date.now() - 840;
  const t0 = Date.now();
  await createMobileCast(async (method) => {
    assert.equal(method, 'ls_bytelink.Create');
    return { visualId: 'v_usb', sourceId: 's_usb' };
  }, {}, { protocol: 3, castName: 'TTLiveStudioIOS' }, recentDestroy);
  const waitedMs = Date.now() - t0;
  assert.ok(waitedMs >= 80, `expected USB mux settle wait, got ${waitedMs}ms`);

  const tWireless = Date.now();
  await createMobileCast(async (method) => {
    if (method === 'ls_bytelink.BonjourCheck') return { bonjourCheck: true };
    return { visualId: 'v_airplay', sourceId: 's_airplay' };
  }, {}, { protocol: 1, castName: 'TTLiveStudioIOS' }, Date.now());
  assert.ok(Date.now() - tWireless < 80);
});

test('syncObsScene clones live Mobile Cast across deferred layout switches without resetting USB session', async () => {
  const sdkCalls = [];
  const emitted = [];
  const oldCastLayer = {
    id: 'cast_portrait_1',
    name: 'Mobile Cast 2',
    kind: 'mobile_cast',
    sourceKey: 'mobile_cast:3:TTLiveStudioIOS',
    payload: { protocol: 3, castName: 'TTLiveStudioIOS' },
    x: 97,
    y: 0,
    width: 887,
    height: 1920,
    sourceWidth: 1170,
    sourceHeight: 2532,
    visible: true,
  };
  const oldEntry = {
    visualId: 'vis_cast_old',
    sourceId: 'src_bytelink_1',
    kind: 'mobile_cast',
    backend: 'ls_bytelink',
    effectiveType: 9,
    sourceWidth: 1170,
    sourceHeight: 2532,
    layer: oldCastLayer,
    signature: buildSceneLayerSignature(oldCastLayer),
    filterMap: new Map(),
  };

  const state = {
    mediaSdkReady: true,
    mediaServerPid: 19304,
    usingLayoutScene: true,
    activeLayoutMode: 1,
    activeSceneId: 'obs_program_1_1',
    activeCanvasId: 'canvas_portrait',
    activeClientSceneId: 'scene_p',
    activeTransitionConfig: { kind: 'cut', durationMs: 300 },
    activeVisualIds: ['vis_cast_old'],
    activeAudioIds: [],
    visualLayerMap: new Map([['cast_portrait_1', oldEntry]]),
    visualRuntimeState: new Map(),
    audioChannelMap: new Map(),
    browserWindows: new Map(),
    pendingTransitionCleanups: new Map(),
    deferredModeSwitchCanvasId: null,
    lastBytelinkDestroyAt: 0,
    lastMobileCastStatus: {
      protocol: 3,
      state: 'streaming',
      eventCode: 0,
      deviceModel: 'iPhone 13',
      castName: 'TTLiveStudioIOS',
    },
    canvasWidth: 1080,
    canvasHeight: 1920,
    canvasFps: 60,
    sceneSwitchSeq: 1,
  };

  const cleanupDeferredTransitionScene = async (cid) => {
    const entry = state.pendingTransitionCleanups.get(String(cid));
    if (!entry) return;
    state.pendingTransitionCleanups.delete(String(cid));
    const activeIds = new Set([...state.visualLayerMap.values()].map((v) => String(v.visualId)));
    for (const [, vEntry] of entry.visualEntries) {
      const shared = vEntry.clonedToVisualId && activeIds.has(String(vEntry.clonedToVisualId));
      if (vEntry.backend === 'ls_bytelink' && !shared) {
        state.lastBytelinkDestroyAt = Date.now();
        state.lastMobileCastStatus = null;
      }
      sdkCalls.push(['ls_canvas.RemoveLayers', { canvasId: entry.canvasId, layerIds: [vEntry.visualId] }]);
      sdkCalls.push(['ls_visual.Remove', { visualIds: [vEntry.visualId] }]);
    }
  };

  const handlers = require('../app/rpc/scene.js')({
    analyzeBitmapPixels,
    app: {},
    applyLayoutCanvasViewport: async () => {},
    buildSceneLayerSignature,
    buildVisualUniAttrForEntry: (_entry, layer, cw, ch, fps) =>
      composeLayerTransformWithClientCrop(layer, cw, ch, fps, 9),
    callMediaSdk: async (method, params) => {
      sdkCalls.push([method, params]);
      if (method === 'ls_layout.CloneVisual') {
        assert.equal(params.originVisualId, 'vis_cast_old');
        return { targetVisualId: 'vis_cast_cloned' };
      }
      if (method === 'ls_layout.AddVisuals') {
        return { failedVisualIds: [] };
      }
      return {};
    },
    cleanupDeferredTransitionScene,
    clearGameFallbackTimer() {},
    clearVisualResyncTimer() {},
    createVisualForLayer: async () => {
      throw new Error('ls_bytelink.Create should not be called when CloneVisual succeeds');
    },
    destroyBrowserSource() {},
    destroyEntryVisualFilters: async () => {},
    electron: {},
    elevateMediaProcessPriorities() {},
    ensureCanvasReady: async (w, h, fps, layoutMode) => {
      state.pendingTransitionCleanups.set('canvas_portrait', {
        canvasId: 'canvas_portrait',
        sceneId: 'obs_program_1_1',
        layoutMode: 1,
        visualEntries: new Map(state.visualLayerMap),
      });
      state.deferredModeSwitchCanvasId = 'canvas_portrait';
      state.visualLayerMap = new Map();
      state.activeVisualIds = [];
      state.activeCanvasId = 'canvas_landscape';
      state.activeSceneId = 'obs_program_0_2';
      state.activeLayoutMode = layoutMode;
      state.canvasWidth = w;
      state.canvasHeight = h;
      state.canvasFps = fps;
    },
    ensureCanvasTransitionFilter: async () => null,
    ensureHeadlessSharedTextureSurface: async () => false,
    enumerateMediaEncoders: async () => ({ audioEncoders: [], videoEncoders: [] }),
    fallbackStuckGameVisualsToWindowWgc: async () => {},
    filterEnumeratedAppAudios,
    flushAllDeferredTransitionScenes: async () => {},
    fs,
    initMediaSdk: async () => {},
    isDefaultAudioDeviceId,
    isProcessPidAlive: () => true,
    layoutCanvasId,
    mergeCaptureWindows,
    nativeImage: {},
    normalizeAecOption,
    normalizeAudioOptions,
    orderVisualIdsTopToBottom,
    path,
    recordAppliedVisualUniAttr() {},
    refreshVisualClientCrop: async () => {},
    resolveAppAudioTarget,
    resolveAndSyncMonitorDevice: async () => {},
    resolveAudioDeviceForChannel,
    resolveLiveWindowParam,
    scheduleWindowFallback() {},
    sendEvent: (name, payload) => emitted.push([name, payload]),
    shouldUseMediaSdkSceneTransition,
    state,
    syncVisualFiltersForEntry: async () => {},
    takeMediaSdkSnapshot: async () => null,
    userDataDir: os.tmpdir(),
    waitForActiveVisualTextures: async () => {},
  });

  const newCastLayer = {
    ...oldCastLayer,
    id: 'cast_landscape_99',
    x: 710,
    y: 0,
    width: 499,
    height: 1080,
  };
  const res = await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_l',
    width: 1920,
    height: 1080,
    fps: 60,
    previewEnabled: true,
    layers: [newCastLayer],
    audioChannels: [],
  });

  assert.equal(res.synced, true);
  assert.equal(state.visualLayerMap.get('cast_landscape_99')?.visualId, 'vis_cast_cloned');
  assert.equal(state.lastBytelinkDestroyAt, 0);
  assert.equal(state.lastMobileCastStatus?.deviceModel, 'iPhone 13');
  assert.equal(state.lastMobileCastStatus?.state, 'streaming');
  assert.ok(
    emitted.some(
      ([ev, p]) =>
        ev === 'mobile_cast.status' &&
        p.layerId === 'cast_landscape_99' &&
        p.state === 'streaming' &&
        p.deviceModel === 'iPhone 13'
    )
  );
  const cloneIdx = sdkCalls.findIndex(([m]) => m === 'ls_layout.CloneVisual');
  const addIdx = sdkCalls.findIndex(([m]) => m === 'ls_layout.AddVisuals');
  const removeOldIdx = sdkCalls.findIndex(([m]) => m === 'ls_visual.Remove');
  assert.ok(cloneIdx >= 0 && addIdx > cloneIdx && removeOldIdx > addIdx);
});

test('buildSceneLayerSignature hashes payload.assetRev for image-backed layer kinds and ignores it on non-image layers', () => {
  for (const kind of [
    'text',
    'color',
    'image',
    'viewer_wishes',
    'stream_alert',
    'alert_box',
    'slideshow',
  ]) {
    const base = {
      id: `${kind}_1`,
      kind,
      sourceKey: `${kind}_1.png`,
      imagePath: `C:\\userdata\\${kind}_1.png`,
      payload: { text: 'Hello' },
    };
    const rev1 = { ...base, payload: { ...base.payload, assetRev: 1 } };
    const rev2 = { ...base, payload: { ...base.payload, assetRev: 2 } };
    assert.notEqual(buildSceneLayerSignature(base), buildSceneLayerSignature(rev1));
    assert.notEqual(buildSceneLayerSignature(rev1), buildSceneLayerSignature(rev2));
  }

  const monA = { id: 'mon_1', kind: 'monitor', sourceKey: 'disp_0', payload: {} };
  const monB = { id: 'mon_1', kind: 'monitor', sourceKey: 'disp_0', payload: { assetRev: 5 } };
  assert.equal(buildSceneLayerSignature(monA), buildSceneLayerSignature(monB));
});

test('syncObsScene reloads regenerated ls_image PNGs in-place on assetRev bump or disk mtime/size change and falls back on swap error', async (t) => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-img-reload-'));
  t.after(() => fs.rmSync(tmpDir, { recursive: true, force: true }));
  const textPng = path.join(tmpDir, 'text_1.png');
  fs.writeFileSync(textPng, Buffer.from('PNG_LINE_1'));

  const sdkCalls = [];
  let sourceSeq = 10;
  let visualSeq = 1;
  let failNextUpdateSource = false;

  const state = {
    mediaSdkReady: true,
    mediaServerPid: 4001,
    usingLayoutScene: true,
    activeLayoutMode: 0,
    activeSceneId: 'obs_program_0_1',
    activeCanvasId: 'canvas_main',
    activeClientSceneId: 'scene_1',
    activeTransitionConfig: { kind: 'cut', durationMs: 300 },
    activeVisualIds: [],
    activeAudioIds: [],
    visualLayerMap: new Map(),
    visualRuntimeState: new Map(),
    audioChannelMap: new Map(),
    browserWindows: new Map(),
    pendingTransitionCleanups: new Map(),
    rawAudioPeaks: new Map(),
    deferredModeSwitchCanvasId: null,
    canvasWidth: 1920,
    canvasHeight: 1080,
    canvasFps: 60,
    sceneSwitchSeq: 1,
  };

  const handlers = require('../app/rpc/scene.js')({
    analyzeBitmapPixels,
    app: {},
    applyLayoutCanvasViewport: async () => {},
    buildSceneLayerSignature,
    buildVisualUniAttrForEntry: (entry, layer, cw, ch, fps) =>
      composeLayerTransformWithClientCrop(
        {
          ...layer,
          sourceWidth: Number(entry?.sourceWidth) || Number(layer.sourceWidth) || cw,
          sourceHeight: Number(entry?.sourceHeight) || Number(layer.sourceHeight) || ch,
        },
        cw,
        ch,
        fps,
        5
      ),
    callMediaSdk: async (method, params) => {
      sdkCalls.push([method, params]);
      if (method === 'ls_layout.AddVisuals') return { failedVisualIds: [] };
      if (method === 'ls_source.CreateSource') return { sourceId: `src_img_${++sourceSeq}` };
      if (method === 'ls_layer.UpdateLayerSource' && failNextUpdateSource) {
        failNextUpdateSource = false;
        throw new Error('simulated UpdateLayerSource failure');
      }
      return {};
    },
    cleanupDeferredTransitionScene: async () => {},
    clearGameFallbackTimer() {},
    clearVisualResyncTimer() {},
    createVisualForLayer: async (layer) => ({
      visualId: `vis_text_${visualSeq++}`,
      sourceId: `src_img_${++sourceSeq}`,
      effectiveType: 5,
      backend: 'ls_image',
      method: 'text',
      matchedLive: true,
      sourceWidth: Number(layer.sourceWidth) || 359,
      sourceHeight: Number(layer.sourceHeight) || 148,
    }),
    destroyBrowserSource() {},
    destroyEntryVisualFilters: async () => {},
    electron: {},
    elevateMediaProcessPriorities() {},
    ensureCanvasReady: async () => {},
    ensureCanvasTransitionFilter: async () => null,
    ensureHeadlessSharedTextureSurface: async () => false,
    enumerateMediaEncoders: async () => ({ audioEncoders: [], videoEncoders: [] }),
    fallbackStuckGameVisualsToWindowWgc: async () => {},
    filterEnumeratedAppAudios,
    flushAllDeferredTransitionScenes: async () => {},
    fs,
    initMediaSdk: async () => {},
    isDefaultAudioDeviceId,
    isProcessPidAlive: () => true,
    layoutCanvasId,
    mergeCaptureWindows,
    nativeImage: {},
    normalizeAecOption,
    normalizeAudioOptions,
    orderVisualIdsTopToBottom,
    path,
    recordAppliedVisualUniAttr() {},
    refreshVisualClientCrop: async () => {},
    resolveAppAudioTarget,
    resolveAndSyncMonitorDevice: async () => {},
    resolveAudioDeviceForChannel,
    resolveLiveWindowParam,
    scheduleWindowFallback() {},
    sendEvent() {},
    shouldUseMediaSdkSceneTransition,
    state,
    syncVisualFiltersForEntry: async () => {},
    takeMediaSdkSnapshot: async () => null,
    userDataDir: tmpDir,
    waitForActiveVisualTextures: async () => {},
  });

  const baseLayer = {
    id: 'txt_1',
    name: 'Headline',
    kind: 'text',
    sourceKey: textPng,
    imagePath: textPng,
    x: 100,
    y: 80,
    width: 359,
    height: 148,
    sourceWidth: 359,
    sourceHeight: 148,
    visible: true,
    payload: { text: 'Line 1', assetRev: 1 },
  };

  // Initial creation records visualId, sourceId, and disk imageStat
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_1',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [baseLayer],
  });
  const entry = state.visualLayerMap.get('txt_1');
  assert.equal(entry.visualId, 'vis_text_1');
  assert.equal(entry.sourceId, 'src_img_11');
  assert.ok(entry.imageStat && entry.imageStat.size === Buffer.byteLength('PNG_LINE_1'));

  // Steady-state sync with unchanged assetRev and unchanged disk file makes zero reload calls
  sdkCalls.length = 0;
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_1',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [baseLayer],
  });
  assert.equal(sdkCalls.some(([m]) => m === 'ls_source.CreateSource'), false);
  assert.equal(sdkCalls.some(([m]) => m === 'ls_visual.Remove'), false);

  // 1) Overwrite text_1.png in-place + bump assetRev (1-line -> 5-line resize): reloads in-place without RemoveLayers flicker
  fs.writeFileSync(textPng, Buffer.from('PNG_FIVE_LINES_REGENERATED_CONTENT'));
  sdkCalls.length = 0;
  const fiveLineLayer = {
    ...baseLayer,
    width: 359,
    height: 740,
    sourceWidth: 359,
    sourceHeight: 740,
    payload: { text: '1\n2\n3\n4\n5', assetRev: 2 },
  };
  const resReload = await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_1',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [fiveLineLayer],
  });
  assert.equal(resReload.layers[0].sourceHeight, 740);
  assert.equal(state.visualLayerMap.get('txt_1').visualId, 'vis_text_1');
  assert.equal(state.visualLayerMap.get('txt_1').sourceId, 'src_img_12');
  assert.equal(sdkCalls.some(([m]) => m === 'ls_canvas.RemoveLayers'), false);
  assert.equal(sdkCalls.some(([m]) => m === 'ls_visual.Remove'), false);
  assert.ok(sdkCalls.some(([m]) => m === 'ls_layer.UpdateLayerSource'));
  assert.deepEqual(
    sdkCalls.find(([m]) => m === 'ls_source.DestorySource')[1],
    { sourceIds: ['src_img_11'] }
  );

  // 2) Disk-only overwrite (same assetRev / same signature, changed file size & mtime) also reloads in-place
  sdkCalls.length = 0;
  fs.writeFileSync(textPng, Buffer.from('PNG_EXTERNAL_OVERWRITE_WITHOUT_ASSET_REV_BUMP_12345'));
  const futureDate = new Date(Date.now() + 5000);
  fs.utimesSync(textPng, futureDate, futureDate);
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_1',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [fiveLineLayer],
  });
  assert.equal(state.visualLayerMap.get('txt_1').visualId, 'vis_text_1');
  assert.equal(state.visualLayerMap.get('txt_1').sourceId, 'src_img_13');
  assert.equal(sdkCalls.some(([m]) => m === 'ls_visual.Remove'), false);
  assert.ok(sdkCalls.some(([m]) => m === 'ls_layer.UpdateLayerSource'));

  // 3) If in-place reload throws, syncObsScene falls back cleanly to destroy + recreate
  sdkCalls.length = 0;
  failNextUpdateSource = true;
  const rev3Layer = {
    ...fiveLineLayer,
    payload: { text: 'Fallback recreate', assetRev: 3 },
  };
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_1',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [rev3Layer],
  });
  assert.ok(sdkCalls.some(([m]) => m === 'ls_visual.Remove'));
  assert.equal(state.visualLayerMap.get('txt_1').visualId, 'vis_text_2');
});

test('syncObsScene clones playing Media Source across dual-scene transitions without cold decode, honors restartOnActive, falls back on CloneVisual failure, and cleans up orphaned sources', async () => {
  const sdkCalls = [];
  let createMediaCalls = 0;
  let cloneMode = 'ok'; // 'ok' | 'zero' | 'empty' | 'throw'

  const mediaScene1 = {
    id: 'media_s1',
    name: 'Intro Loop',
    kind: 'media',
    sourceKey: 'C:\\videos\\loop.mp4',
    mediaPath: 'C:\\videos\\loop.mp4',
    mediaLoop: true,
    mediaHardDecode: true,
    mediaRestartOnActive: false,
    mediaVolume: 0.8,
    mediaMuted: false,
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
    sourceWidth: 1920,
    sourceHeight: 1080,
    visible: true,
    payload: { monitorType: 1 },
  };

  const state = {
    mediaSdkReady: true,
    mediaServerPid: 5120,
    usingLayoutScene: true,
    activeLayoutMode: 0,
    activeSceneId: 'obs_scene_0_1',
    activeCanvasId: 'canvas_s1',
    activeClientSceneId: 'scene_1',
    activeTransitionConfig: { kind: 'fade', durationMs: 300, direction: 0, color: 0 },
    activeVisualIds: ['vis_media_orig'],
    activeAudioIds: [],
    visualLayerMap: new Map([
      [
        'media_s1',
        {
          visualId: 'vis_media_orig',
          sourceId: 'src_media_shared',
          kind: 'media',
          backend: 'ls_fav',
          effectiveType: 4,
          method: 'media',
          matchedLive: true,
          sourceWidth: 1920,
          sourceHeight: 1080,
          layer: mediaScene1,
          signature: buildSceneLayerSignature(mediaScene1),
          filterMap: new Map(),
        },
      ],
    ]),
    visualRuntimeState: new Map(),
    audioChannelMap: new Map(),
    browserWindows: new Map(),
    pendingTransitionCleanups: new Map(),
    rawAudioPeaks: new Map([
      ['vis_media_orig', { left: 0.6, right: 0.6, updatedAt: Date.now() }],
      ['src_media_shared', { left: 0.6, right: 0.6, updatedAt: Date.now() }],
    ]),
    deferredModeSwitchCanvasId: null,
    canvasWidth: 1920,
    canvasHeight: 1080,
    canvasFps: 60,
    sceneSwitchSeq: 1,
  };

  let sceneCanvasSeq = 1;
  const cleanupDeferredTransitionScene = async (oldCid) => {
    const key = String(oldCid || '');
    const entry = state.pendingTransitionCleanups.get(key);
    if (!entry) return;
    state.pendingTransitionCleanups.delete(key);
    if (entry.timer) clearTimeout(entry.timer);
    const activeSourceIds = new Set();
    const activeVisualIds = new Set();
    for (const cur of state.visualLayerMap.values()) {
      if (cur?.visualId) activeVisualIds.add(String(cur.visualId));
      if (cur?.sourceId) activeSourceIds.add(String(cur.sourceId));
    }
    const ids = [];
    for (const [, vEntry] of entry.visualEntries || []) {
      const shared = Boolean(
        (vEntry.clonedToVisualId && activeVisualIds.has(String(vEntry.clonedToVisualId))) ||
          (vEntry.sourceId && activeSourceIds.has(String(vEntry.sourceId)))
      );
      if (vEntry.visualId) {
        state.rawAudioPeaks.delete(String(vEntry.visualId));
        ids.push(vEntry.visualId);
      }
      if (vEntry.sourceId && !shared) {
        state.rawAudioPeaks.delete(String(vEntry.sourceId));
      }
    }
    if (ids.length) {
      sdkCalls.push(['ls_canvas.RemoveLayers', { canvasId: entry.canvasId, layerIds: ids }]);
      sdkCalls.push(['ls_visual.Remove', { visualIds: ids }]);
    }
  };

  const handlers = require('../app/rpc/scene.js')({
    analyzeBitmapPixels,
    app: {},
    applyLayoutCanvasViewport: async () => {},
    buildSceneLayerSignature,
    buildVisualUniAttrForEntry: (_entry, layer, cw, ch, fps) =>
      composeLayerTransformWithClientCrop(layer, cw, ch, fps, 4),
    callMediaSdk: async (method, params) => {
      sdkCalls.push([method, params]);
      if (method === 'ls_layout.CreateScene') {
        const cid = `canvas_s${++sceneCanvasSeq}`;
        return { sceneId: params.sceneInfo.sceneId, canvasIds: [cid, '0'] };
      }
      if (method === 'ls_layout.CloneVisual') {
        if (cloneMode === 'throw') throw new Error('CloneVisual unsupported');
        if (cloneMode === 'zero') return { targetVisualId: '0' };
        if (cloneMode === 'empty') return {};
        return { targetVisualId: `vis_media_clone_${sceneCanvasSeq}` };
      }
      if (method === 'ls_layout.AddVisuals') return { failedVisualIds: [] };
      return {};
    },
    cleanupDeferredTransitionScene,
    clearGameFallbackTimer() {},
    clearVisualResyncTimer() {},
    createVisualForLayer: async (layer) => {
      createMediaCalls += 1;
      return {
        visualId: `vis_media_fresh_${createMediaCalls}`,
        sourceId: `src_media_fresh_${createMediaCalls}`,
        effectiveType: 4,
        backend: 'ls_media',
        method: 'media',
        matchedLive: true,
        sourceWidth: Number(layer.sourceWidth) || 1920,
        sourceHeight: Number(layer.sourceHeight) || 1080,
      };
    },
    destroyBrowserSource() {},
    destroyEntryVisualFilters: async () => {},
    electron: {},
    elevateMediaProcessPriorities() {},
    ensureCanvasReady: async () => {},
    ensureCanvasTransitionFilter: async () => 'flt_fade_1',
    ensureHeadlessSharedTextureSurface: async () => false,
    enumerateMediaEncoders: async () => ({ audioEncoders: [], videoEncoders: [] }),
    fallbackStuckGameVisualsToWindowWgc: async () => {},
    filterEnumeratedAppAudios,
    flushAllDeferredTransitionScenes: async () => {
      for (const k of [...state.pendingTransitionCleanups.keys()]) {
        await cleanupDeferredTransitionScene(k);
      }
    },
    fs,
    initMediaSdk: async () => {},
    isDefaultAudioDeviceId,
    isProcessPidAlive: () => true,
    layoutCanvasId,
    mergeCaptureWindows,
    nativeImage: {},
    normalizeAecOption,
    normalizeAudioOptions,
    orderVisualIdsTopToBottom,
    path,
    recordAppliedVisualUniAttr() {},
    refreshVisualClientCrop: async () => {},
    resolveAppAudioTarget,
    resolveAndSyncMonitorDevice: async () => {},
    resolveAudioDeviceForChannel,
    resolveLiveWindowParam,
    scheduleWindowFallback() {},
    sendEvent() {},
    shouldUseMediaSdkSceneTransition,
    state,
    syncVisualFiltersForEntry: async () => {},
    takeMediaSdkSnapshot: async () => null,
    userDataDir: os.tmpdir(),
    waitForActiveVisualTextures: async () => {},
  });

  // 1) Scene 1 -> Scene 2 (PiP framing, same media signature, no restartOnActive): clones via ls_layout.CloneVisual!
  const mediaScene2 = {
    ...mediaScene1,
    id: 'media_s2',
    x: 80,
    y: 40,
    width: 640,
    height: 360,
  };
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_2',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [mediaScene2],
  });
  assert.equal(createMediaCalls, 0);
  const clonedEntry = state.visualLayerMap.get('media_s2');
  assert.equal(clonedEntry.visualId, 'vis_media_clone_2');
  assert.equal(clonedEntry.sourceId, 'src_media_shared');
  const cloneCall = sdkCalls.find(([m]) => m === 'ls_layout.CloneVisual');
  assert.ok(cloneCall);
  assert.equal(cloneCall[1].originVisualId, 'vis_media_orig');
  assert.deepEqual(cloneCall[1].visualUniAttr.transform.translate, { x: 80, y: 40 });

  // Finish Scene 1 outgoing transition cleanup: origin visual removed, shared sourceId peaks retained
  await cleanupDeferredTransitionScene('canvas_s1');
  assert.equal(state.rawAudioPeaks.has('vis_media_orig'), false);
  assert.equal(state.rawAudioPeaks.has('src_media_shared'), true);

  // 2) Scene 2 -> Scene 3 with payload.restartOnActive = true: skips CloneVisual and cold-creates from 0:00
  sdkCalls.length = 0;
  const restartLayer = {
    ...mediaScene2,
    id: 'media_s3_restart',
    payload: { ...mediaScene2.payload, restartOnActive: true },
  };
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_3',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [restartLayer],
  });
  assert.equal(sdkCalls.some(([m]) => m === 'ls_layout.CloneVisual'), false);
  assert.equal(createMediaCalls, 1);
  // Cleanup Scene 2 outgoing scene: shared sourceId is no longer referenced by Scene 3 -> freed!
  await cleanupDeferredTransitionScene('canvas_s2');
  assert.equal(state.rawAudioPeaks.has('src_media_shared'), false);

  // 3) Scene 3 -> Scene 4 with normal media (backend='ls_media'), then test CloneVisual returning '0' & throwing fallback
  const nonRestartS4 = { ...mediaScene1, id: 'media_s4' };
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_4',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [nonRestartS4],
  });
  assert.equal(createMediaCalls, 2);
  assert.equal(state.visualLayerMap.get('media_s4').backend, 'ls_media');

  // CloneVisual works for backend === 'ls_media' too
  sdkCalls.length = 0;
  await handlers['mediasdk.syncObsScene']({
    sceneId: 'scene_5',
    width: 1920,
    height: 1080,
    fps: 60,
    layers: [{ ...nonRestartS4, id: 'media_s5' }],
  });
  assert.equal(sdkCalls.some(([m]) => m === 'ls_layout.CloneVisual'), true);
  assert.equal(createMediaCalls, 2);

  // If CloneVisual returns '0' or throws, syncObsScene falls back cleanly to createVisualForLayer
  for (const [idx, badMode] of ['zero', 'throw'].entries()) {
    cloneMode = badMode;
    sdkCalls.length = 0;
    const prevCreates = createMediaCalls;
    await handlers['mediasdk.syncObsScene']({
      sceneId: `scene_fb_${idx}`,
      width: 1920,
      height: 1080,
      fps: 60,
      layers: [{ ...nonRestartS4, id: `media_fb_${idx}` }],
    });
    assert.equal(sdkCalls.some(([m]) => m === 'ls_layout.CloneVisual'), true);
    assert.equal(createMediaCalls, prevCreates + 1);
  }
});
