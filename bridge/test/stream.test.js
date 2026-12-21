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
  normalizeMediaSdkPerf,
  resolveAppAudioTarget,
  normalizeEnumeratedAudioEncoders,
  resolveAudioEncoder,
  selectSoftwareVideoPreset,
  resolveVideoEncoder,
  resolveEffectiveVisualMonitorType,
  normalizeStartStreamConfig,
  classifyStreamEvent,
  normalizeAudioOptions,
  shouldCaptureGameViaWindowWgc,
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
  ansOptionToSpeexSuppressDb,
  buildAudioSettingParam,
  buildFavCreateParam,
  buildRecordStreamConfig,
  buildCanvasTransitionFilterPayload,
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

test('BLOAT_EXCLUSIONS explicitly excludes Lynx, AISDK, static bundles, locales, and plugins', () => {
  for (const forbidden of [
    'lynx.dll',
    'aisdk',
    'static',
    'plugins',
    'live_interaction_sdk_rs_nodejs',
  ]) {
    assert.ok(BLOAT_EXCLUSIONS.includes(forbidden), `missing exclusion: ${forbidden}`);
  }
});

test('resolveAudioEncoder and resolveVideoEncoder resolve real 1.41.2 plugin names and codecParamJson', () => {
  // MediaSDK_Server.exe Layout::EnumAudioENC returns ["FAAC", "FFMEPG_AAC"], which must map to
  // MapStartStreamParam keys ["FDK_AAC", "FFMPEG_AAC"]
  const rawSdkAudioEnum = ['FAAC', 'FFMEPG_AAC'];
  assert.deepEqual(normalizeEnumeratedAudioEncoders(rawSdkAudioEnum), ['FDK_AAC', 'FFMPEG_AAC']);
  assert.deepEqual(resolveAudioEncoder(rawSdkAudioEnum, 'aac', 160), {
    codecName: 'FFMPEG_AAC',
    bitrate: 160,
  });
  assert.deepEqual(resolveAudioEncoder(rawSdkAudioEnum, 'FAAC', 160), {
    codecName: 'FDK_AAC',
    bitrate: 160,
  });
  assert.deepEqual(resolveAudioEncoder(rawSdkAudioEnum, 'FFMEPG_AAC', 128), {
    codecName: 'FFMPEG_AAC',
    bitrate: 128,
  });

  const realAudioPlugins = ['FDK_AAC', 'FFMPEG_AAC'];
  assert.deepEqual(resolveAudioEncoder(realAudioPlugins, 'aac', 160), {
    codecName: 'FFMPEG_AAC',
    bitrate: 160,
  });
  assert.deepEqual(resolveAudioEncoder(realAudioPlugins, '', 256), {
    codecName: 'FFMPEG_AAC',
    bitrate: 256,
  });
  assert.deepEqual(resolveAudioEncoder(['FDK_AAC'], '', 192), {
    codecName: 'FDK_AAC',
    bitrate: 192,
  });
  assert.deepEqual(resolveAudioEncoder(realAudioPlugins, 'ffmpeg_aac', 128), {
    codecName: 'FFMPEG_AAC',
    bitrate: 128,
  });

  const realVideoPlugins = [
    { name: 'ByteVC0', codec: '\u0000', hardware: false },
    { name: 'ByteVC1', codec: '\u0001', hardware: false },
    { name: 'H264_QSV_EX', codec: '\u0000', hardware: true },
    { name: 'H264_NVENC', codec: '\u0000', hardware: true },
    { name: 'H264_NVENC_EX', codec: '\u0000', hardware: true },
    { name: 'HEVC_NVENC_EX', codec: '\u0001', hardware: true },
  ];

  const autoVideo = resolveVideoEncoder(realVideoPlugins, 'auto', 6000);
  assert.equal(autoVideo.codecName, 'H264_NVENC_EX');
  assert.equal(autoVideo.codec, 'h264');
  assert.equal(autoVideo.bitrate, 6000);
  assert.equal(autoVideo.hardware, true);
  assert.deepEqual(JSON.parse(autoVideo.codecParamJson), {
    b_frames: 2,
    key_sec: 2,
    preset: 'p4',
    rate_control: 'VBR',
    lookahead: 0,
    temporal_aq: false,
  });

  const hevcVideo = resolveVideoEncoder(realVideoPlugins, 'hevc', 5000);
  assert.equal(hevcVideo.codecName, 'HEVC_NVENC_EX');
  assert.equal(JSON.parse(hevcVideo.codecParamJson).temporal_aq, false);
  assert.equal(JSON.parse(hevcVideo.codecParamJson).preset, 'p4');

  const softVideo = resolveVideoEncoder(realVideoPlugins, 'software', 4000, {
    cpuCount: 12,
    totalMemBytes: 16 * 1024 * 1024 * 1024,
  });
  assert.equal(softVideo.codecName, 'ByteVC0');
  assert.equal(JSON.parse(softVideo.codecParamJson).preset, 'superfast');

  // Low-spec PCs (<8 CPU threads or <7.5 GiB RAM) automatically get ByteVC0 ultrafast
  const lowSpecSoft = resolveVideoEncoder(realVideoPlugins, 'software', 3200, {
    cpuCount: 4,
    totalMemBytes: 8 * 1024 * 1024 * 1024,
  });
  assert.equal(JSON.parse(lowSpecSoft.codecParamJson).preset, 'ultrafast');
  assert.equal(selectSoftwareVideoPreset({ cpuCount: 16, totalMemBytes: 4 * 1024 ** 3 }), 'ultrafast');

  // Anti-double Mobile Cast audio when Desktop Audio captures the same endpoint as Monitoring Output
  assert.equal(
    resolveEffectiveVisualMonitorType(3, 'dev_vm_vaio', [
      { kind: 'speaker', deviceId: 'dev_vm_vaio', lastChannel: { muted: false, volume: 1.0 } },
    ]),
    2
  );
  assert.equal(
    resolveEffectiveVisualMonitorType(3, 'dev_vm_vaio', [
      { kind: 'speaker', deviceId: 'dev_vm_vaio', lastChannel: { muted: true, volume: 1.0 } },
    ]),
    3
  );
  assert.equal(
    resolveEffectiveVisualMonitorType(3, 'dev_headphones', [
      { kind: 'speaker', deviceId: 'dev_vm_vaio', lastChannel: { muted: false, volume: 1.0 } },
    ]),
    3
  );

  // Disabled H264_QSV_EX is skipped when resolving QSV fallback
  const qsvFallback = resolveVideoEncoder(
    [{ name: 'H264_QSV_EX', codec: 'h264', hardware: true }, { name: 'ByteVC0', codec: 'h264', hardware: false }],
    'auto',
    3500
  );
  assert.equal(qsvFallback.codecName, 'ByteVC0');
});

test('explicit H.264 encoders stay distinct and cannot silently switch to a different backend', () => {
  const plugins = ['ByteVC0', 'H264_NVENC', 'H264_NVENC_EX'];
  for (const name of plugins) {
    assert.equal(resolveVideoEncoder(plugins, name).codecName, name);
  }
  assert.equal(resolveVideoEncoder(plugins, 'h264').codecName, 'H264_NVENC_EX');
  assert.equal(resolveVideoEncoder(['ByteVC0'], 'h264').codecName, 'ByteVC0');
  assert.equal(resolveVideoEncoder(['H264_NVENC'], 'H264_NVENC_EX').codecName, 'H264_NVENC');
  assert.equal(resolveVideoEncoder(['H264_NVENC_EX'], 'H264_NVENC').codecName, 'H264_NVENC_EX');
  for (const request of ['H264_NVENC_EX', 'NVENC', 'H264_AMF', 'QSV']) {
    assert.throws(() => resolveVideoEncoder(['ByteVC0'], request), /unavailable/);
  }
  assert.throws(() => resolveVideoEncoder([], 'H264_NVENC'), /H264_NVENC.*unavailable/);
  assert.throws(() => resolveVideoEncoder(['H264_NVENC'], 'ByteVC0'), /ByteVC0.*unavailable/);
});

test('normalizeStartStreamConfig and ls_rtmp.StartStream round-trip VideoCodec, AudioCodec, audioTrack=1, and SEI', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);

  const resolvedAudio = resolveAudioEncoder(['FDK_AAC', 'FFMPEG_AAC'], 'aac', 160);
  const resolvedVideo = resolveVideoEncoder(
    [{ name: 'H264_NVENC_EX', codec: 'h264', hardware: true }],
    '',
    6000
  );

  const normalized = normalizeStartStreamConfig(
    {
      roomId: '7717347040850955015',
      width: 1080,
      height: 1920,
      fps: 60,
      isGameTopic: false,
      streamConfig: {
        streamId: '2138196182345711700',
        streamInfo: {
          url: 'rtmpq://push-rtmp-f5-sg01.tiktokcdn.com/game',
          key: 'stream-2138196182345711700',
          reconnectCount: 1,
          reconnectTime: 5,
          type: 7,
          cdnIps: '203.0.113.1',
          plainText: '{"uid":"1","roomId":"7717347040850955015","aid":8311,"timestamp":"1700000000"}',
          delay: 0,
          vpaasConfig: '{}',
        },
        videoCodec: { bitrate: 6000 },
        audioCodec: { codecName: 'aac', bitrate: 160 },
        strategy: { strategy: 1, minBitrate: 3000 },
        audioTrack: 0, // Legacy broken 0 must be upgraded to 1 (AUDIO_TRACK_0)
        fallbackStreamInfo: null,
      },
    },
    resolvedVideo,
    resolvedAudio
  );

  assert.equal(normalized.audioTrack, 1);
  assert.equal(normalized.videoModelId, 0);
  assert.equal(normalized.codecId, 'VIDEO_CODEC_ID_0');
  assert.equal(normalized.flvMetadataOrientation, 'vertical');
  assert.equal(normalized.topicType, 0);
  assert.equal(normalized.audioCodec.codecName, 'FFMPEG_AAC');
  assert.equal(normalized.videoCodec.codecName, 'H264_NVENC_EX');
  assert.equal(normalized.strategy.strategy, 2); // ABR_SENSITIVE
  assert.equal(normalized.strategy.minBitrate, 1800); // 30% of 6000 kbps
  assert.equal(normalized.fallbackStreamInfo, undefined);
  assert.equal(normalized.streamInfo.cipher, '7717347040850955015');

  const startEnv = codec.encodeRpcCall('ls_rtmp.StartStream', 'call_99', {
    streams: [normalized],
    reason: 0,
  });
  assert.ok(Buffer.isBuffer(startEnv.requestHeader));
  assert.ok(startEnv.serializedData.length > 40);

  const StartReqType = codec.root.lookupType('ls_rtmp.StartStream.Request');
  const decodedStart = StartReqType.decode(startEnv.serializedData);
  assert.equal(decodedStart.streams.length, 1);
  const wireStream = decodedStart.streams[0];
  assert.equal(wireStream.streamId, '2138196182345711700');
  assert.equal(wireStream.audioTrack, 1);
  assert.equal(wireStream.codecId, 'VIDEO_CODEC_ID_0');
  assert.equal(wireStream.flvMetadataOrientation, 'vertical');
  assert.equal(wireStream.topicType, 0);
  assert.equal(wireStream.videoCodec.codecName, 'H264_NVENC_EX');
  assert.equal(wireStream.videoCodec.bitrate, 6000);
  assert.ok(wireStream.videoCodec.codecParamJson.includes('"preset":"p4"'));
  assert.ok(wireStream.videoCodec.codecParamJson.includes('"lookahead":0'));
  assert.ok(wireStream.videoCodec.codecParamJson.includes('"key_sec":2'));
  assert.equal(wireStream.audioCodec.codecName, 'FFMPEG_AAC');
  assert.equal(wireStream.audioCodec.bitrate, 160);
  assert.equal(Object.prototype.hasOwnProperty.call(wireStream, 'fallbackStreamInfo'), false);

  const roomEnv = codec.encodeRpcCall('ls_rtmp.SetStreamRoomID', 'call_room', {
    roomId: '7717347040850955015',
  });
  assert.ok(roomEnv.serializedData.length > 4);

  const seiEnv = codec.encodeRpcCall('ls_rtmp.SetMultipleIFrameSEI', 'call_sei', {
    seiInfos: [
      {
        videoModelId: 0,
        flushImmediately: true,
        seiOpt: 1,
        seiType: 1,
        key: 'ttls_live_scene',
        sei: 'live_studio',
      },
    ],
  });
  const SeiReqType = codec.root.lookupType('ls_rtmp.SetMultipleIFrameSEI.Request');
  const decodedSei = SeiReqType.decode(seiEnv.serializedData);
  assert.equal(decodedSei.seiInfos[0].key, 'ttls_live_scene');
  assert.equal(decodedSei.seiInfos[0].sei, 'live_studio');

  const reconfigEnv = codec.encodeRpcCall('ls_videoqualitymanager.ReconfigVideoOutput', 'call_100', {
    streamId: 'str_101',
    width: 1280,
    height: 720,
    fps: 30,
    reason: 'perf',
    abrStrategy: '{"up":2500,"down":1250}',
  });
  assert.ok(reconfigEnv.serializedData.length > 10);
});

test('OnStreamEvent decodes and classifyStreamEvent distinguishes connected, fallback, and fatal encoder/stream errors', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const StreamEvtType = codec.root.lookupType('ls_state.Callback.RTMP.OnStreamEvent');

  const connectedBuf = Buffer.from(
    StreamEvtType.encode(
      StreamEvtType.create({
        streamId: '2138196182345711700',
        action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_CONNECTED,
        code: STREAM_OUTPUT_CODE.OUTPUT_SUCCESS,
        extra: '',
        timeEpoch: 1700000000,
        curType: 7,
        fallbackType: 0,
      })
    ).finish()
  );
  const decodedConnected = codec.decodeEventPayload(
    'ls_state.Callback.RTMP.OnStreamEvent',
    connectedBuf
  );
  assert.equal(decodedConnected.streamId, '2138196182345711700');
  const clsOk = classifyStreamEvent(decodedConnected);
  assert.equal(clsOk.status, 'connected');
  assert.equal(clsOk.isFatal, false);

  const errCode3Buf = Buffer.from(
    StreamEvtType.encode(
      StreamEvtType.create({
        streamId: '2138196182345711700',
        action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_DISCONNECTED,
        code: STREAM_OUTPUT_CODE.OUTPUT_INVALID_STREAM,
        extra: 'Failed to create audio encoder',
        timeEpoch: 1700000001,
        curType: 7,
        fallbackType: 0,
      })
    ).finish()
  );
  const decodedErr3 = codec.decodeEventPayload('ls_state.Callback.RTMP.OnStreamEvent', errCode3Buf);
  const clsErr3 = classifyStreamEvent(decodedErr3);
  assert.equal(clsErr3.status, 'error');
  assert.equal(clsErr3.isFatal, true);
  assert.match(clsErr3.errorMessage, /OUTPUT_INVALID_STREAM/);

  const encodeFailCls = classifyStreamEvent({
    streamId: '2138196182345711700',
    action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_ENCODE_FAILED,
    code: STREAM_OUTPUT_CODE.OUTPUT_INVALID_AUDIO_CODEC,
    extra: 'audio encoder source failed',
  });
  assert.equal(encodeFailCls.status, 'error');
  assert.equal(encodeFailCls.isFatal, true);
  assert.match(encodeFailCls.errorMessage, /OUTPUT_INVALID_AUDIO_CODEC/);

  const fallbackCls = classifyStreamEvent({
    streamId: '2138196182345711700',
    action: STREAM_OUTPUT_ACTION.OUTPUT_ACTION_FALLBACK,
    code: STREAM_OUTPUT_CODE.OUTPUT_CONNECT_FAILED,
    curType: 7,
    fallbackType: 1,
  });
  assert.equal(fallbackCls.status, 'reconnecting');
  assert.equal(fallbackCls.isFatal, false);
});

test('Lyrax microphone vs non-Lyrax speaker loopback SetAudioUniAttr omits proto3_optional ANS/AGC on non-Lyrax', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const SetAttrReq = codec.root.lookupType('ls_audio.SetAudioUniAttr.Request');

  const normOpts = normalizeAudioOptions(4, 0);
  assert.deepEqual(normOpts, { ansOption: 5, agcOption: 0 });

  const micEnv = codec.encodeRpcCall('ls_audio.SetAudioUniAttr', 'call_mic', {
    audioId: 'aud_mic',
    audioUniAttr: {
      settingParam: { volume: 1.0, mute: false, syncOffset: 0, downMixMono: false },
      ansOption: normOpts.ansOption,
      agcOption: normOpts.agcOption,
    },
  });
  const decodedMic = SetAttrReq.decode(micEnv.serializedData);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedMic.audioUniAttr, 'ansOption'), true);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedMic.audioUniAttr, 'agcOption'), true);

  const spkEnv = codec.encodeRpcCall('ls_audio.SetAudioUniAttr', 'call_spk', {
    audioId: 'aud_spk',
    audioUniAttr: {
      settingParam: { volume: 1.0, mute: false, syncOffset: 0, downMixMono: false },
    },
  });
  const decodedSpk = SetAttrReq.decode(spkEnv.serializedData);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedSpk.audioUniAttr, 'ansOption'), false);
  assert.equal(Object.prototype.hasOwnProperty.call(decodedSpk.audioUniAttr, 'agcOption'), false);

  const PeakType = codec.root.lookupType('ls_state.Callback.Audio.OnAudioPeakEvent');
  const peakBuf = Buffer.from(
    PeakType.encode(
      PeakType.create({
        info: [{ audioId: 'aud_mic', peak: [0.25, 0.5], devicePeak: [0.25, 0.5], isTrack: false }],
      })
    ).finish()
  );
  const decodedPeak = codec.decodeEventPayload('ls_state.Callback.Audio.OnAudioPeakEvent', peakBuf);
  assert.equal(decodedPeak.info.length, 1);
  assert.equal(decodedPeak.info[0].audioId, 'aud_mic');
});

test('resolveAudioDeviceForChannel resolves "default" mic and speaker to live system defaults and preserves explicit devices', () => {
  assert.equal(DEFAULT_AUDIO_DEVICE_ID, 'default');
  assert.equal(isDefaultAudioDeviceId('default'), true);
  assert.equal(isDefaultAudioDeviceId(' DEFAULT '), true);
  assert.equal(isDefaultAudioDeviceId('{0.0.0.00000000}.{abc}'), false);

  const liveAudio = {
    defaultInput: {
      id: '{0.0.1.00000000}.{mic-def}',
      name: 'Voicemeeter Out B1',
      deviceTransportType: '',
    },
    defaultOutput: {
      id: '{0.0.0.00000000}.{spk-def}',
      name: 'Voicemeeter Input',
      deviceTransportType: '',
    },
    microphones: [
      { id: '{0.0.1.00000000}.{mic-1}', name: 'Other Mic' },
      { id: '{0.0.1.00000000}.{mic-def}', name: 'Voicemeeter Out B1' },
    ],
    speakers: [
      { id: '{0.0.0.00000000}.{cable-in}', name: 'CABLE In 16ch' },
      { id: '{0.0.0.00000000}.{spk-def}', name: 'Voicemeeter Input' },
    ],
  };

  // Default speaker must resolve to system defaultOutput, NOT speakers[0] (CABLE In 16ch)
  const defSpk = resolveAudioDeviceForChannel(
    { id: 'aud_spk_1', kind: 'speaker', device: { id: 'default', name: 'Default' } },
    liveAudio
  );
  assert.equal(defSpk.resolved, true);
  assert.equal(defSpk.usesDefault, true);
  assert.equal(defSpk.deviceId, '{0.0.0.00000000}.{spk-def}');
  assert.equal(defSpk.device.name, 'Voicemeeter Input');

  const defMic = resolveAudioDeviceForChannel(
    { id: 'aud_mic_1', kind: 'mic', device: { id: 'default', name: 'Default' } },
    liveAudio
  );
  assert.equal(defMic.resolved, true);
  assert.equal(defMic.usesDefault, true);
  assert.equal(defMic.deviceId, '{0.0.1.00000000}.{mic-def}');
  assert.equal(defMic.device.name, 'Voicemeeter Out B1');

  // Explicit user-chosen device stays pinned and gets enriched live name
  const explicit = resolveAudioDeviceForChannel(
    { id: 'aud_spk_2', kind: 'speaker', device: { id: '{0.0.0.00000000}.{cable-in}', name: '' } },
    liveAudio
  );
  assert.equal(explicit.resolved, true);
  assert.equal(explicit.usesDefault, false);
  assert.equal(explicit.deviceId, '{0.0.0.00000000}.{cable-in}');
  assert.equal(explicit.device.name, 'CABLE In 16ch');

  // Fallback to first enumerated device only when default endpoint is unavailable
  const fallbackSpk = resolveAudioDeviceForChannel(
    { id: 'aud_spk_3', kind: 'speaker', device: { id: 'default' } },
    { defaultOutput: null, speakers: liveAudio.speakers }
  );
  assert.equal(fallbackSpk.resolved, true);
  assert.equal(fallbackSpk.deviceId, '{0.0.0.00000000}.{cable-in}');
});

test('filterEnumeratedAppAudios and resolveAppAudioTarget re-resolve live PIDs across game restarts and round-trip CreateAPPAudio', (t) => {
  assert.equal(parsePositivePid('5792'), 5792);
  assert.equal(parsePositivePid('5792_app_output'), 5792);
  assert.equal(parsePositivePid(0), 0);
  assert.equal(parsePositivePid('default'), 0);

  const filtered = filterEnumeratedAppAudios([
    { id: '100', name: 'MediaSDK_Server.exe', exe: 'C:\\app\\MediaSDK_Server.exe' },
    { id: '101', name: 'TikTok LIVE Studio.exe', exe: 'C:\\app\\TikTok LIVE Studio.exe' },
    { id: '102', name: 'tiktok-studio-lite.exe', exe: 'C:\\app\\tiktok-studio-lite.exe' },
    { id: '4200', name: 'javaw.exe', exe: '\\Device\\HarddiskVolume3\\Program Files\\Java\\bin\\javaw.exe' },
    { id: '5792', name: 'Discord.exe', exe: '\\Device\\HarddiskVolume3\\Discord\\Discord.exe' },
  ]);
  assert.equal(filtered.length, 2);
  assert.deepEqual(
    filtered.map((a) => a.id),
    ['4200', '5792']
  );

  // Restarted Minecraft: saved pid 1111 is stale, live EnumAppAudio has javaw.exe at pid 4200
  const reResolved = resolveAppAudioTarget(
    {
      id: 'aud_app_mc',
      kind: 'app',
      name: 'Minecraft Audio',
      target: { pid: 1111, exeName: 'javaw.exe', windowTitle: 'Minecraft 1.21.4' },
    },
    {
      appAudios: filtered,
      windows: [
        { pid: '4200', executeName: 'javaw.exe', titleName: 'Minecraft 1.21.4' },
      ],
      games: [],
      isPidAlive: (pid) => pid === 4200,
    }
  );
  assert.equal(reResolved.resolved, true);
  assert.equal(reResolved.pid, '4200');
  assert.equal(reResolved.device.id, '4200');
  assert.equal(reResolved.reResolved, true);
  assert.equal(reResolved.matchedVia, 'appAudioExe');

  // Game running before it has opened an audio session yet -> resolves from live games/windows list
  const silentGame = resolveAppAudioTarget(
    {
      id: 'aud_app_bedrock',
      kind: 'app',
      name: 'Minecraft Bedrock Audio',
      target: { pid: 0, exeName: 'Minecraft.Windows.exe', windowTitle: 'Minecraft' },
    },
    {
      appAudios: filtered,
      windows: [],
      games: [{ pid: '8820', executeName: 'Minecraft.Windows.exe', titleName: 'Minecraft' }],
      isPidAlive: (pid) => pid === 8820,
    }
  );
  assert.equal(silentGame.resolved, true);
  assert.equal(silentGame.pid, '8820');
  assert.equal(silentGame.matchedVia, 'windowExe');

  // Dead PID with no live exe match -> unresolved
  const dead = resolveAppAudioTarget(
    {
      id: 'aud_app_gone',
      kind: 'app',
      name: 'Closed Game',
      target: { pid: 7777, exeName: 'closedgame.exe', windowTitle: '' },
    },
    {
      appAudios: filtered,
      windows: [],
      games: [],
      isPidAlive: () => false,
    }
  );
  assert.equal(dead.resolved, false);

  // Proto round-trip for ls_audio.CreateAPPAudio and ls_audio.SystemSupportAppAudio
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);
  const appReqEnv = codec.encodeRpcCall('ls_audio.CreateAPPAudio', 'call_app_1', {
    audioUniAttr: {
      type: 2,
      audioTrack: 1,
      device: reResolved.device,
      settingParam: { volume: 1.0, mute: false, syncOffset: 0, downMixMono: false },
      captureParam: {},
    },
    excludePid: false,
  });
  const CreateAppReq = codec.root.lookupType('ls_audio.CreateAPPAudio.Request');
  const decodedAppReq = CreateAppReq.decode(appReqEnv.serializedData);
  assert.equal(decodedAppReq.audioUniAttr.type, 2);
  assert.equal(decodedAppReq.audioUniAttr.audioTrack, 1);
  assert.equal(decodedAppReq.audioUniAttr.device.id, '4200');
  assert.equal(decodedAppReq.excludePid, false);

  const SupportResp = codec.root.lookupType('ls_audio.SystemSupportAppAudio.Response');
  const supportBuf = Buffer.from(SupportResp.encode(SupportResp.create({ support: true })).finish());
  const decodedSupport = codec.decodeResponsePayload('ls_audio.SystemSupportAppAudio', supportBuf);
  assert.equal(decodedSupport.support, true);
});

test('buildAudioSettingParam, buildFavCreateParam, buildRecordStreamConfig, and buildCanvasTransitionFilterPayload encode into 1.41.2 protos', (t) => {
  const protoPath = ensureProtoJsonPathOrSkip(t);
  if (!protoPath) return;
  const codec = createProtoCodec(protoPath);

  const audioSetting = buildAudioSettingParam({
    volume: 1.25,
    muted: false,
    syncOffsetMs: 120,
    mono: true,
    balance: -0.5,
    monitorType: 'monitor_and_output',
  });
  assert.deepEqual(audioSetting, {
    volume: 1.25,
    mute: false,
    syncOffset: 120,
    downMixMono: true,
    balanceing: 0.25,
    monitorType: 3,
  });
  assert.equal(normalizeAudioMonitorType('monitor_only'), 2);
  assert.equal(normalizeAudioMonitorType('stream'), 1);
  assert.equal(normalizeAecOption('open'), 1);
  assert.equal(normalizeAecOption('auto'), 2);
  assert.equal(normalizeAecOption('off'), 0);

  const favParam = buildFavCreateParam({
    mediaPath: 'C:\\Videos\\intro.mp4',
    mediaLoop: true,
    mediaHardDecode: true,
    mediaRestartOnActive: true,
    mediaVolume: 0.8,
  });
  const favEnv = codec.encodeRpcCall('ls_fav.Create', 'fav1', {
    visualUniAttr: { type: 4, visible: true },
    createParam: favParam,
  });
  const FavReq = codec.root.lookupType('ls_fav.Create.Request');
  const decodedFav = FavReq.decode(favEnv.serializedData);
  assert.equal(decodedFav.createParam.materialParam.path, 'C:\\Videos\\intro.mp4');
  assert.equal(decodedFav.createParam.materialParam.loop, true);
  assert.equal(decodedFav.createParam.enableHardDecode, true);

  const rec = buildRecordStreamConfig({
    streamId: 'rec_test_1',
    outputPath: 'C:\\Videos\\out.mp4',
    bitrateKbps: 10000,
    preferredVideoCodec: 'H264_NVENC_EX',
    availableVideoEncoders: [{ name: 'H264_NVENC_EX', codec: 'h264', hardware: true }],
    availableAudioEncoders: ['FDK_AAC'],
  });
  const recEnv = codec.encodeRpcCall('ls_rtmp.StartStream', 'rec1', {
    streams: [rec.streamConfig],
    reason: 1, // START_RECORD
  });
  const StartReq = codec.root.lookupType('ls_rtmp.StartStream.Request');
  const decodedRec = StartReq.decode(recEnv.serializedData);
  assert.equal(decodedRec.reason, 1);
  assert.equal(decodedRec.streams[0].streamInfo.type, 2);
  assert.equal(decodedRec.streams[0].streamInfo.url, 'C:\\Videos\\out.mp4');
  assert.equal(decodedRec.streams[0].videoCodec.codecName, 'H264_NVENC_EX');
  assert.equal(decodedRec.streams[0].videoCodec.bitrate, 10000);
  assert.equal(JSON.parse(decodedRec.streams[0].videoCodec.codecParamJson).preset, 'p4');
  assert.equal(decodedRec.streams[0].audioCodec.codecName, 'FDK_AAC');

  assert.equal(buildCanvasTransitionFilterPayload({ kind: 'cut', durationMs: 300 }), null);
  const fade = buildCanvasTransitionFilterPayload({ kind: 'fade', durationMs: 450 });
  const CfReq = codec.root.lookupType('ls_canvasfilter.Create.Request');
  const decodedFade = CfReq.decode(codec.encodeRpcCall('ls_canvasfilter.Create', 'cf1', fade).serializedData);
  assert.equal(decodedFade.filterType, 1);
  assert.equal(decodedFade.canvasFilter.transitionFilter.transitionType, 4);
  assert.equal(Number(decodedFade.canvasFilter.transitionFilter.durationMs), 450);
});

test('recording a still without audio uses silent PCM, never a capture device, and rejects empty output', async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-rec-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const outputPath = path.join(dir, 'still.mp4');
  const state = { mediaSdkReady: true, activeCanvasId: 'canvas', activeVisualIds: [], audioChannelMap: new Map() };
  const sources = new Set();
  const streamEventListeners = new Set();
  const handlers = require('../app/rpc/stream.js')({
    state, path, fs, buildRecordStreamConfig, streamEventListeners,
    enumerateMediaEncoders: async () => ({
      videoEncoders: ['ByteVC0', 'H264_NVENC_EX', 'H264_NVENC'],
      audioEncoders: ['FDK_AAC', 'FFMPEG_AAC'],
    }),
    initMediaSdk: async () => {}, waitForActiveVisualTextures: async () => {},
    checkAllDynamicVisualsForSizeChanges: async () => {},
    async callMediaSdk(method, p) {
      switch (method) {
        case 'ls_audio.CreatePCMAudio':
          assert.equal(p.audioUniAttr.audioTrack, 1);
          sources.add('pcm');
          return { audioId: 'pcm' };
        case 'ls_audio.UpdatePCM':
          assert.ok(sources.has(p.audioId));
          for (const channel of [p.buffer.bufferL, p.buffer.bufferR]) {
            assert.equal(channel.length, p.captureParam.frames * 4);
            assert.ok(channel.length && channel.every(value => value === 0));
          }
          return {};
        case 'ls_audio.RemoveAudio': sources.delete(p.audioId); return {};
        case 'ls_rtmp.StartStream':
          assert.equal(sources.size, state.audioChannelMap.size ? 0 : 1);
          assert.equal(p.streams[0].videoCodec.codecName, state.audioChannelMap.size ? 'ByteVC0' : 'H264_NVENC');
          assert.equal(p.streams[0].audioCodec.codecName, 'FFMPEG_AAC');
          fs.writeFileSync(outputPath, '');
          return {};
        case 'ls_rtmp.StopStream':
          for (const notify of streamEventListeners) notify({ streamId: p.streamIds[0] }, { status: 'disconnected' });
          return {};
        default: assert.fail(`Unexpected recording input: ${method}`);
      }
    },
  });
  await assert.rejects(handlers['mediasdk.startRecording']({ outputDir: dir, outputPath }), /visible source/);
  state.activeVisualIds.push('still');
  await assert.rejects(
    handlers['mediasdk.startRecording']({ outputDir: dir, outputPath, videoCodec: 'H264_AMF' }),
    /H264_AMF.*unavailable/
  );
  for (const channel of [null, 'speaker']) {
    if (channel) state.audioChannelMap.set(channel, { audioId: 'real' });
    const videoCodec = channel ? 'ByteVC0' : 'H264_NVENC';
    const result = await handlers['mediasdk.startRecording']({
      outputDir: dir, outputPath, videoCodec, audioCodec: 'FFMPEG_AAC',
    });
    assert.equal(result.videoEncoder, videoCodec);
    await assert.rejects(handlers['mediasdk.stopRecording'](), /No recording data/);
    assert.equal(sources.size, 0);
    assert.equal(state.isRecording, false);
  }
});

test('default microphone replacement keeps a mixer mute even if the old endpoint vanished', async () => {
  const entry = {
    kind: 'mic', usesDefault: true, deviceId: 'old', audioId: 'input1', isLyrax: true,
    lastChannel: { id: 'mic', kind: 'mic', device: { id: 'default' }, muted: false, volume: 0.7 },
  };
  const state = { mediaSdkReady: true, audioChannelMap: new Map([['mic', entry]]) };
  const updates = [];
  const audio = require('../app/rpc/audio.js')({
    state,
    async callMediaSdk(_method, { audioId, audioUniAttr }) {
      if (audioId === 'input1') throw new Error('endpoint removed');
      updates.push(audioUniAttr.settingParam);
    },
  });
  await assert.rejects(
    audio['mediasdk.updateAudioChannel']({ id: 'mic', muted: true, syncOffsetMs: 125 }),
    /endpoint removed/
  );
  const [change] = detectDefaultAudioChanges(state.audioChannelMap, { id: 'usb' }, null);
  const device = resolveAudioDeviceForChannel(entry.lastChannel, { defaultInput: change.newDevice });
  assert.equal(device.deviceId, 'usb');
  const creation = buildAudioSettingParam(entry.lastChannel);
  assert.equal(creation.mute, true);
  assert.equal(creation.volume, 0.7);
  assert.equal(creation.syncOffset, 125);
  entry.audioId = 'input2';
  await audio['mediasdk.updateAudioChannel']({ id: 'mic', volume: 0.4 });
  await audio['mediasdk.updateAudioChannel']({ id: 'mic', muted: false });
  assert.deepEqual(updates[0], { ...creation, volume: 0.4 });
  assert.deepEqual(updates[1], { mute: false });
  assert.equal(buildAudioSettingParam(entry.lastChannel).mute, false);
});

test('microphone balance uses native center and fader changes leave timing, routing and DSP alone', async () => {
  for (const [balance, expected] of [[undefined, 0.5], [0, 0.5], [-1, 0], [1, 1], [NaN, 0.5]]) {
    assert.equal(buildAudioSettingParam({ balance }).balanceing, expected);
  }
  const entry = { audioId: 'a', kind: 'mic', isLyrax: true, lastChannel: { mono: true, ansOption: 2 } };
  const state = { mediaSdkReady: true, audioChannelMap: new Map([['mic', entry]]) };
  const updates = [];
  const audio = require('../app/rpc/audio.js')({
    state, async callMediaSdk(_, { audioUniAttr }) { updates.push(audioUniAttr); },
  });
  const set = params => audio['mediasdk.updateAudioChannel']({ id: 'mic', ...params });
  await set({ syncOffsetMs: 180 });
  await set({ syncOffsetMs: 180, mono: true, ansOption: 2 });
  await set({ volume: 0.75 });
  await set({ mono: false, ansOption: 0 });
  assert.equal(updates[0].settingParam.balanceing, 0.5);
  assert.equal(updates[0].settingParam.downMixMono, true);
  assert.deepEqual(updates.slice(1), [
    { settingParam: { volume: 0.75 } },
    { settingParam: { downMixMono: false }, ansOption: 0 },
  ]);
});

test('recorder waits for its own trailer even if LIVE disconnects first', async () => {
  const streamEventListeners = new Set();
  const state = { mediaSdkReady: true, isRecording: true, activeRecordStreamId: 'rec', activeRecordOutputPath: 'test.mp4' };
  let closed = false;
  const handlers = require('../app/rpc/stream.js')({
    state, streamEventListeners, fs: { statSync: () => ({ size: closed ? 2048 : 48 }) },
    async callMediaSdk() {
      for (const notify of streamEventListeners) notify({ streamId: 'live' }, { status: 'disconnected' });
      setImmediate(() => {
        closed = true;
        for (const notify of streamEventListeners) notify({ streamId: 'rec' }, { status: 'disconnected' });
      });
    },
  });
  const result = await handlers['mediasdk.stopRecording']();
  assert.equal(result.stopped && closed, true);
  assert.equal(streamEventListeners.size, 0);
});

test('a disconnect cannot turn nonempty partial recording bytes into a saved file', async () => {
  const state = {
    mediaSdkReady: true, isRecording: true, activeRecordStreamId: 'rec',
    activeRecordOutputPath: 'partial.mp4',
  };
  const handlers = require('../app/rpc/stream.js')({
    state,
    streamEventListeners: new Set(),
    fs: { statSync: () => ({ size: 1024 }) },
    async callMediaSdk() {
      state.mediaSdkReady = false;
    },
  });
  await assert.rejects(handlers['mediasdk.stopRecording'](), /disconnected/);
  assert.equal(state.isRecording, false);
  state.mediaSdkReady = true;
  await assert.rejects(handlers['mediasdk.stopRecording'](), /No active recording/);
});

test('an SDK disconnect rejects a pending stream start and its video confirmation together', async () => {
  const streamEventListeners = new Set();
  const state = { mediaSdkReady: true, audioChannelMap: new Map([['mic', {}]]) };
  const handlers = require('../app/rpc/stream.js')({
    state, streamEventListeners, resolveAudioEncoder, resolveVideoEncoder, normalizeStartStreamConfig,
    initMediaSdk: async () => {}, elevateMediaProcessPriorities() {}, ensureCanvasReady: async () => {},
    ensureHeadlessSharedTextureSurface: async () => {}, waitForActiveVisualTextures: async () => {},
    checkAllDynamicVisualsForSizeChanges: async () => {}, captureGuard: { takeScreenChecks() {} },
    enumerateMediaEncoders: async () => ({
      audioEncoders: ['FDK_AAC'],
      videoEncoders: ['ByteVC0', 'H264_NVENC_EX', 'H264_NVENC'],
    }),
    async callMediaSdk(method, params) {
      if (method === 'ls_rtmp.SetStreamRoomID') return {};
      assert.equal(method, 'ls_rtmp.StartStream');
      assert.equal(params.streams[0].videoCodec.codecName, 'H264_NVENC');
      state.mediaSdkReady = false;
      state.activeStreamId = null;
      for (const listener of streamEventListeners) {
        listener({}, { status: 'error', errorMessage: 'SDK disconnected' });
      }
      throw new Error('RPC disconnected');
    },
  });
  await assert.rejects(handlers['mediasdk.startStream']({
    roomId: '123', videoCodecName: 'H264_NVENC',
    streamConfig: {
      streamId: '456', streamInfo: { url: 'rtmp://example.test/live' }, videoCodec: { codecName: 'ByteVC0' },
    },
  }), /disconnected/);
  assert.equal(state.isStreaming, false);
  assert.equal(streamEventListeners.size, 0);
});

test('shutdown finishes an in-flight room on its original host and retries only unconfirmed closure', async () => {
  let notifyCreating;
  let completeCreation;
  const creating = new Promise(resolve => { notifyCreating = resolve; });
  const state = { mediaSdkReady: true, webcastBaseUrl: 'https://webcast.tiktokv.com' };
  const requests = [];
  const handlers = require('../app/rpc/stream.js')({
    state, buildCreateRoomTopicParams, liveIm: { stop() {} },
    syncSessionCookiesAcrossDomains: async () => {},
    async ttFetchJson(url, options) {
      if (url.endsWith('/create_info/')) return { status_code: 0, data: {} };
      if (url.endsWith('/create/')) {
        return new Promise(resolve => {
          completeCreation = resolve;
          notifyCreating();
        });
      }
      requests.push([url, options.body]);
      return { status_code: requests.length === 1 ? 500 : 0 };
    },
  });
  const opening = handlers['webcast.createRoom']({ title: 'Test' });
  await creating;
  state.shuttingDown = true;
  const closing = handlers['webcast.finishRoom']();
  const alsoClosing = handlers['webcast.finishRoom']();
  completeCreation({ status_code: 0, data: { id_str: '7123456789012345678' } });
  await opening;
  await Promise.all([closing, alsoClosing].map(result => assert.rejects(result, /did not confirm/)));
  state.webcastBaseUrl = 'https://changed.example.test';
  await handlers['webcast.finishRoom']();
  await handlers['webcast.finishRoom']();
  const close = ['https://webcast.tiktokv.com/webcast/room/ping/anchor/', 'room_id=7123456789012345678&status=4'];
  assert.deepEqual(requests, [close, close]);
});

test('detectDefaultAudioChanges detects Windows default input/output switches while preserving explicit devices', () => {
  const entries = [
    ['aud_spk', { kind: 'speaker', deviceId: 'spk_old', usesDefault: true }],
    ['aud_mic', { kind: 'mic', deviceId: 'mic_old', usesDefault: true }],
    ['aud_pinned', { kind: 'mic', deviceId: 'mic_pinned', usesDefault: false }],
    ['aud_app', { kind: 'app', deviceId: '4242', usesDefault: false }],
  ];
  const changes = detectDefaultAudioChanges(
    entries,
    { id: 'mic_new_usb', name: 'USB Mic' },
    { id: 'spk_new_headset', name: 'Headset' }
  );
  assert.equal(changes.length, 2);
  assert.equal(changes[0].clientAid, 'aud_spk');
  assert.equal(changes[0].newDeviceId, 'spk_new_headset');
  assert.equal(changes[1].clientAid, 'aud_mic');
  assert.equal(changes[1].newDeviceId, 'mic_new_usb');

  // No changes when IDs already match current system defaults
  const noChanges = detectDefaultAudioChanges(
    [
      ['aud_spk', { kind: 'speaker', deviceId: 'spk_new_headset', usesDefault: true }],
      ['aud_mic', { kind: 'mic', deviceId: 'mic_new_usb', usesDefault: true }],
    ],
    { id: 'mic_new_usb', name: 'USB Mic' },
    { id: 'spk_new_headset', name: 'Headset' }
  );
  assert.equal(noChanges.length, 0);
});

test('normalizeStartStreamConfig enables fast QUIC to TCP RTMP failover only when fallbackStreamInfo exists', () => {
  const resolvedAudio = { codecName: 'FDK_AAC', bitrate: 160 };
  const resolvedVideo = {
    codecName: 'H264_NVENC_EX',
    codec: 'h264',
    bitrate: 6000,
    hardware: true,
    codecParamJson: '{}',
  };

  const withFallback = normalizeStartStreamConfig(
    {
      roomId: '7717347040850955015',
      width: 1920,
      height: 1080,
      fps: 60,
      isGameTopic: true,
      streamConfig: {
        streamId: '2138196182345711701',
        streamInfo: {
          url: 'rtmpq://push-rtmp-f5-sg01.tiktokcdn.com/game',
          key: 'stream-key',
          reconnectCount: 1,
          reconnectTime: 5,
          type: 7,
          vpaasConfig: '{"open_timeout":10000,"rw_timeout":10000}',
        },
        fallbackStreamInfo: {
          url: 'rtmp://push-rtmp-f5-sg01.tiktokcdn.com/game',
          key: 'stream-key',
          reconnectCount: 3,
          reconnectTime: 5,
          type: 1,
        },
      },
    },
    resolvedVideo,
    resolvedAudio
  );

  assert.equal(withFallback.flvMetadataOrientation, 'horizontal');
  assert.equal(withFallback.streamInfo.reconnectCount, 0);
  assert.equal(withFallback.streamInfo.reconnectTime, 1);
  assert.equal(JSON.parse(withFallback.streamInfo.vpaasConfig).open_timeout, 4000);
  assert.equal(withFallback.fallbackStreamInfo.type, 1);

  const withoutFallback = normalizeStartStreamConfig(
    {
      roomId: '7717347040850955015',
      width: 1920,
      height: 1080,
      fps: 60,
      streamConfig: {
        streamId: '2138196182345711702',
        streamInfo: {
          url: 'rtmpq://push-rtmp-f5-sg01.tiktokcdn.com/game',
          key: 'stream-key',
          reconnectCount: 2,
          reconnectTime: 5,
          type: 7,
          vpaasConfig: '{"open_timeout":10000}',
        },
        fallbackStreamInfo: null,
      },
    },
    resolvedVideo,
    resolvedAudio
  );
  assert.equal(withoutFallback.streamInfo.reconnectCount, 2);
  assert.equal(JSON.parse(withoutFallback.streamInfo.vpaasConfig).open_timeout, 10000);
});

test('mediasdk.startStream distinguishes server connection timeout from encoder video stall', async () => {
  const makeHarness = (connectTransport) => {
    const streamEventListeners = new Set();
    const state = { mediaSdkReady: true, audioChannelMap: new Map([['mic', {}]]) };
    const handlers = require('../app/rpc/stream.js')({
      state,
      streamEventListeners,
      resolveAudioEncoder,
      resolveVideoEncoder,
      normalizeStartStreamConfig,
      initMediaSdk: async () => {},
      elevateMediaProcessPriorities() {},
      ensureCanvasReady: async () => {},
      ensureHeadlessSharedTextureSurface: async () => {},
      waitForActiveVisualTextures: async () => {},
      checkAllDynamicVisualsForSizeChanges: async () => {},
      captureGuard: { takeScreenChecks() {} },
      enumerateMediaEncoders: async () => ({
        audioEncoders: ['FDK_AAC'],
        videoEncoders: ['H264_NVENC_EX'],
      }),
      async callMediaSdk(method) {
        if (method === 'ls_rtmp.StartStream' && connectTransport) {
          for (const notify of streamEventListeners) {
            notify({ streamId: '456' }, { status: 'connected' });
          }
        }
        if (method === 'ls_rtmp.IsStreamInProcess') {
          return { isStreaming: connectTransport };
        }
        if (method === 'ls_rtmp.GetActiveStatistic') {
          return { videoSendBitrate: 0, videoSendFps: 0 };
        }
        return {};
      },
    });
    return handlers['mediasdk.startStream']({
      roomId: '123',
      confirmTimeoutMs: 60,
      streamConfig: {
        streamId: '456',
        streamInfo: { url: 'rtmpq://example.test/live', type: 7 },
      },
    });
  };

  await assert.rejects(makeHarness(false), /Could not connect to TikTok LIVE server/);
  await assert.rejects(makeHarness(true), /No outgoing video confirmed/);
});

test('audio_capture attaches Speex noise suppression on non-Lyrax mics and keeps Lyrax mics on native AINR', async () => {
  assert.equal(ansOptionToSpeexSuppressDb(0), 0);
  assert.equal(ansOptionToSpeexSuppressDb(1), -15);
  assert.equal(ansOptionToSpeexSuppressDb(2), -30);
  assert.equal(ansOptionToSpeexSuppressDb(5), -30);
  assert.equal(ansOptionToSpeexSuppressDb(3), -45);

  const audioCapture = require('../app/runtime/audio_capture.js');
  const calls = [];
  const state = { mediaSdkReady: true, shuttingDown: false, rawAudioPeaks: new Map() };
  const callMediaSdk = async (method, params) => {
    calls.push([method, params]);
    if (method === 'ls_audio.CreateWASAudio') return { audioId: 'aud_1' };
    if (method === 'ls_audio.StartAudioCapture') return { audioCaptureId: 'cap_1' };
    if (method === 'ls_audiofilter.Create') return { filterId: 'flt_speex_1' };
    return {};
  };

  const fallbackItem = {
    ch: { volume: 1, muted: false, mono: true, ansOption: 2, agcOption: 1, aecOption: 0 },
    normKind: 'mic',
    deviceId: 'usb_mic',
    device: { id: 'usb_mic', name: 'USB Mic' },
    usesDefault: false,
  };
  const fallbackEntry = await audioCapture.openCapture(callMediaSdk, state, fallbackItem, false);
  assert.equal(fallbackEntry.isLyrax, false);
  assert.equal(fallbackEntry.speexFilterId, 'flt_speex_1');
  assert.equal(fallbackEntry.appliedSpeexDb, -30);
  assert.ok(
    calls.some(
      ([m, p]) =>
        m === 'ls_audiofilter.Create' &&
        p.filterType === 1 &&
        p.audioFilter.speexNoiseSuppressFilter.suppressLevel === -30
    )
  );
  assert.ok(
    calls.some(([m, p]) => m === 'ls_audio.AddFilter' && p.audioId === 'aud_1' && p.filterId === 'flt_speex_1')
  );

  // Escalating suppression to High (-45 dB) updates the attached Speex filter in-place
  fallbackEntry.lastChannel = { ...fallbackItem.ch, ansOption: 3 };
  await audioCapture.applyControls(callMediaSdk, fallbackEntry);
  assert.equal(fallbackEntry.appliedSpeexDb, -45);
  assert.ok(
    calls.some(
      ([m, p]) =>
        m === 'ls_audiofilter.SetAudioFilter' &&
        p.filterId === 'flt_speex_1' &&
        p.audioFilter.speexNoiseSuppressFilter.suppressLevel === -45
    )
  );

  // Turning suppression Off detaches and removes the Speex filter cleanly
  fallbackEntry.lastChannel = { ...fallbackItem.ch, ansOption: 0 };
  await audioCapture.applyControls(callMediaSdk, fallbackEntry);
  assert.equal(fallbackEntry.speexFilterId, '');
  assert.ok(calls.some(([m, p]) => m === 'ls_audio.RemoveFilter' && p.filterId === 'flt_speex_1'));
  assert.ok(calls.some(([m, p]) => m === 'ls_audiofilter.Remove' && p.filterId === 'flt_speex_1'));

  // Primary Lyrax mic sends ansOption to SetAudioUniAttr without creating a duplicate Speex filter
  calls.length = 0;
  const lyraxEntry = await audioCapture.openCapture(callMediaSdk, state, fallbackItem, true);
  assert.equal(lyraxEntry.isLyrax, true);
  assert.equal(lyraxEntry.speexFilterId, '');
  assert.equal(calls.some(([m]) => m === 'ls_audiofilter.Create'), false);
  assert.ok(calls.some(([m, p]) => m === 'ls_audio.SetAudioUniAttr' && p.audioUniAttr.ansOption === 2));
});

test('normalizeMediaSdkPerf normalizes 1.41.2 PerformanceInfo + VideoAdapterInfo and preserves legacy mock rates', () => {
  const createStreamRpcHandlers = require('../app/rpc/stream.js');
  assert.equal(createStreamRpcHandlers.normalizeMediaSdkPerf, normalizeMediaSdkPerf);

  // Real 1.41.2 MediaSDK_Server.exe PerformanceInfo (0..100 floats) + VideoAdapterInfo (uint64 strings 0..100)
  const rawPerf = {
    info: {
      cpuUsage: 0.23,
      cpuGlobalUsage: 19.94,
      cpuGlobalUtilization: 29.58,
      memoryUsage: 64.26,
      sdkMemoryUsage: 2.16,
      totalMemory: '17179869184',
      activeFps: 60,
      presentReadyFps: 60,
      commitMemoryUsage: 58.12,
    },
  };
  const rawDeviceInfo = {
    devices: [
      {
        adapterModel: 'NVIDIA GeForce RTX 4050 Laptop GPU',
        gpu_3dTotal: '38',
        gpu_3dUsage: '11',
        gpuDedicatedMemoryTotal: '6439305216',
        gpuDedicatedMemoryUsage: '1426063360',
        isEncodeActive: true,
      },
      {
        adapterModel: 'AMD Radeon(TM) Graphics',
        gpu_3dTotal: '4',
        gpu_3dUsage: '0',
        isEncodeActive: false,
      },
    ],
  };

  const normalized = normalizeMediaSdkPerf(rawPerf, rawDeviceInfo);
  assert.equal(normalized.cpuRate, 29.6);
  assert.equal(normalized.memRate, 64.3);
  assert.equal(normalized.gpuRate, 38);
  assert.equal(normalized.info, rawPerf.info);

  // Sub-1% percentages from MediaSDK_Server (e.g. 0.23% idle process CPU) stay 0.2%, never x100 -> 23%
  const subPercent = normalizeMediaSdkPerf(
    { info: { cpuUsage: 0.23, cpuGlobalUsage: 0, cpuGlobalUtilization: 0, sdkMemoryUsage: 0.84 } },
    null
  );
  assert.equal(subPercent.cpuRate, 0.2);
  assert.equal(subPercent.memRate, 0.8);
  assert.equal(subPercent.gpuRate, 0);

  // CPU fallback chain (cpuGlobalUtilization -> cpuGlobalUsage -> cpuUsage) and hybrid GPU fallback
  const fallbackPerf = normalizeMediaSdkPerf(
    { info: { cpuGlobalUtilization: 0, cpuGlobalUsage: 18.44, cpuUsage: 1.2, memoryUsage: 47.01 } },
    {
      devices: [
        { adapterModel: 'Primary dGPU', gpu_3dTotal: '0', gpu_3dUsage: '0', isEncodeActive: true },
        { adapterModel: 'Secondary iGPU', gpu_3dTotal: '27', gpu_3dUsage: '6', isEncodeActive: false },
      ],
    }
  );
  assert.equal(fallbackPerf.cpuRate, 18.4);
  assert.equal(fallbackPerf.memRate, 47);
  assert.equal(fallbackPerf.gpuRate, 27);

  // Clamping and malformed input resilience
  const clamped = normalizeMediaSdkPerf(
    { info: { cpuGlobalUtilization: 142.7, memoryUsage: -5 } },
    { devices: [{ gpu_3dUsage: '115', isEncodeActive: true }] }
  );
  assert.equal(clamped.cpuRate, 100);
  assert.equal(clamped.memRate, 0);
  assert.equal(clamped.gpuRate, 100);
  assert.deepEqual(normalizeMediaSdkPerf(null, undefined), { cpuRate: 0, memRate: 0, gpuRate: 0 });
  assert.deepEqual(normalizeMediaSdkPerf({}, null), { cpuRate: 0, memRate: 0, gpuRate: 0 });

  // Backwards compatibility with direct cpuRate / memRate / gpuRate mocks (including partial overrides)
  const legacyMock = normalizeMediaSdkPerf(
    { cpuRate: 33.5, gpuRate: 48, info: { cpuGlobalUtilization: 91.2, memoryUsage: 51.24 } },
    { devices: [{ gpu_3dTotal: '99', isEncodeActive: true }] }
  );
  assert.equal(legacyMock.cpuRate, 33.5);
  assert.equal(legacyMock.memRate, 51.2);
  assert.equal(legacyMock.gpuRate, 48);
  assert.deepEqual(legacyMock.info, { cpuGlobalUtilization: 91.2, memoryUsage: 51.24 });
});

test('direct zero perf fields fall back to computed values', () => {
  // A partial payload with cpuRate: 0 must not hide info.cpuGlobalUtilization.
  const n = normalizeMediaSdkPerf(
    { cpuRate: 0, gpuRate: 0, info: { cpuGlobalUtilization: 42.5 } },
    { devices: [{ gpu_3dTotal: '55', isEncodeActive: true }] }
  );
  assert.equal(n.cpuRate, 42.5);
  assert.equal(n.gpuRate, 55);
  // A real non-zero direct value still wins.
  const direct = normalizeMediaSdkPerf({ cpuRate: 33, gpuRate: 44 }, null);
  assert.equal(direct.cpuRate, 33);
  assert.equal(direct.gpuRate, 44);
});

test('mediasdk.getStats skips GetDeviceInfo when idle and throttles GetDeviceInfo to >= 5000ms while streaming', async () => {
  const createStreamRpcHandlers = require('../app/rpc/stream.js');
  let fakeNow = 10_000;
  let gpuTotalStr = '44';
  let failDeviceInfo = false;
  let perfPayload = {
    info: {
      cpuGlobalUtilization: 31.24,
      memoryUsage: 62.81,
      activeFps: 60,
    },
  };
  const sdkCalls = [];
  const monitorCalls = [];

  const state = {
    mediaSdkReady: false,
    shuttingDown: false,
    isStreaming: false,
    activeStreamId: null,
    mediaServerPid: 22276,
    activeVideoEncoder: 'H264_NVENC_EX',
    activeAudioEncoder: 'FDK_AAC',
    lastStreamError: null,
  };

  const handlers = createStreamRpcHandlers({
    now: () => fakeNow,
    state,
    streamEventListeners: new Set(),
    captureGuard: {
      takeScreenChecks: () => ({ checked: 1 }),
      monitor: () => monitorCalls.push(fakeNow),
    },
    async callMediaSdk(method, params) {
      sdkCalls.push({ method, params, at: fakeNow });
      if (method === 'ls_config.GetPerformance') return perfPayload;
      if (method === 'ls_config.GetDeviceInfo') {
        if (failDeviceInfo) throw new Error('DXGI adapter query failed');
        return {
          devices: [
            {
              adapterModel: 'NVIDIA GeForce RTX 4050 Laptop GPU',
              gpu_3dTotal: gpuTotalStr,
              gpu_3dUsage: '12',
              isEncodeActive: true,
            },
          ],
        };
      }
      if (method === 'ls_rtmp.GetActiveStatistic') {
        return { videoSendBitrate: 6000, videoSendFps: 60 };
      }
      if (method === 'ls_rtmp.IsStreamInProcess') {
        return { isStreaming: true };
      }
      return {};
    },
  });

  // 1. Offline before MediaSDK ready: zero IPC calls
  const offlineStats = await handlers['mediasdk.getStats']();
  assert.equal(offlineStats.ready, false);
  assert.deepEqual(offlineStats.perf, {});
  assert.equal(sdkCalls.length, 0);

  // 2. Idle ready state (not streaming, no streamId): calls GetPerformance ONLY, zero GetDeviceInfo IPC
  state.mediaSdkReady = true;
  const idleStats = await handlers['mediasdk.getStats']();
  assert.equal(idleStats.ready, true);
  assert.equal(idleStats.isStreaming, false);
  assert.equal(idleStats.perf.cpuRate, 31.2);
  assert.equal(idleStats.perf.memRate, 62.8);
  assert.equal(idleStats.perf.gpuRate, 0);
  assert.equal(idleStats.perf.info.activeFps, 60);
  assert.deepEqual(
    sdkCalls.map((c) => c.method),
    ['ls_config.GetPerformance']
  );
  assert.equal(monitorCalls.length, 0);

  // 3. Active stream: queries GetDeviceInfo once and caches across polls within 5000ms
  sdkCalls.length = 0;
  state.activeStreamId = 'stream_live_1';
  state.isStreaming = true;
  const liveStats1 = await handlers['mediasdk.getStats']();
  assert.equal(liveStats1.isStreaming, true);
  assert.equal(liveStats1.perf.gpuRate, 44);
  assert.equal(sdkCalls.filter((c) => c.method === 'ls_config.GetDeviceInfo').length, 1);
  assert.equal(monitorCalls.length, 1);

  fakeNow += 2000;
  gpuTotalStr = '59';
  const liveStatsCached = await handlers['mediasdk.getStats']();
  assert.equal(liveStatsCached.perf.gpuRate, 44);
  assert.equal(sdkCalls.filter((c) => c.method === 'ls_config.GetDeviceInfo').length, 1);

  fakeNow += 2999; // 4999ms elapsed (< 5000ms)
  const liveStatsStillCached = await handlers['mediasdk.getStats']();
  assert.equal(liveStatsStillCached.perf.gpuRate, 44);
  assert.equal(sdkCalls.filter((c) => c.method === 'ls_config.GetDeviceInfo').length, 1);

  // 4. At >= 5000ms elapsed, refreshes GetDeviceInfo snapshot
  fakeNow += 1; // 5000ms elapsed
  const liveStatsRefreshed = await handlers['mediasdk.getStats']();
  assert.equal(liveStatsRefreshed.perf.gpuRate, 59);
  assert.equal(sdkCalls.filter((c) => c.method === 'ls_config.GetDeviceInfo').length, 2);

  // 5. Graceful fallback to null/0 when GetDeviceInfo throws (and throttles error retries for 5000ms)
  fakeNow += 5000;
  failDeviceInfo = true;
  const errStats = await handlers['mediasdk.getStats']();
  assert.equal(errStats.perf.cpuRate, 31.2);
  assert.equal(errStats.perf.gpuRate, 0);
  assert.equal(sdkCalls.filter((c) => c.method === 'ls_config.GetDeviceInfo').length, 3);

  fakeNow += 1000;
  await handlers['mediasdk.getStats']();
  assert.equal(sdkCalls.filter((c) => c.method === 'ls_config.GetDeviceInfo').length, 3);

  // 6. Legacy mock perf object returned directly by GetPerformance remains backwards-compatible
  perfPayload = { cpuRate: 22.5, memRate: 49, gpuRate: 71.5 };
  const mockPerfStats = await handlers['mediasdk.getStats']();
  assert.deepEqual(mockPerfStats.perf, { cpuRate: 22.5, memRate: 49, gpuRate: 71.5 });
});

test('cold-boot listSources({ includeCameras: false }) and browser_source runtime avoid eager camera or partition init', async () => {
  const createSceneRpcHandlers = require('../app/rpc/scene.js');
  const createBrowserSourceRuntime = require('../app/runtime/browser_source.js');

  const sdkMethods = [];
  const sceneHandlers = createSceneRpcHandlers({
    state: { mediaServerPid: 22276 },
    fs: { existsSync: () => false },
    path,
    initMediaSdk: async () => {},
    enumerateMediaEncoders: async () => ({
      audioEncoders: ['FDK_AAC'],
      videoEncoders: ['H264_NVENC_EX'],
    }),
    filterEnumeratedAppAudios,
    mergeCaptureWindows,
    sendEvent() {},
    async callMediaSdk(method) {
      sdkMethods.push(method);
      return {};
    },
  });

  const coldRes = await sceneHandlers['mediasdk.listSources']({ includeCameras: false });
  assert.deepEqual(coldRes.cameras, []);
  assert.equal(sdkMethods.includes('ls_camera.EnumInputs'), false);

  sdkMethods.length = 0;
  await sceneHandlers['mediasdk.listSources']({});
  assert.equal(sdkMethods.includes('ls_camera.EnumInputs'), true);

  // Browser partition session is untouched until createBrowserVisualLayer actually opens a Browser Source
  const partitionCalls = [];
  const browserRt = createBrowserSourceRuntime({
    BROWSER_DEBUG_LOG_KEEP_BYTES: 32768,
    BROWSER_DEBUG_LOG_MAX_BYTES: 65536,
    BROWSER_PREVIEW_MIN_INTERVAL_MS: 200,
    BROWSER_SOURCE_PARTITION: 'persist:browser-sources',
    BrowserWindow: function UnusedWin() {
      throw new Error('BrowserWindow must not be constructed while idle');
    },
    electron: {},
    app: { getName: () => 'TikTok LIVE Studio' },
    appDir: path.join(__dirname, '..', 'app'),
    buildBrowserVisibilityOverrideScript,
    buildVisualUniAttrFromLayer: () => ({}),
    callMediaSdk: async () => ({}),
    clampBrowserSourceDimensions,
    deleteBrowserFrameFiles,
    fs,
    isAllowedBrowserNavigationUrl,
    isShuttingDown: () => false,
    isSolidOpaqueWhiteBgra,
    normalizeConsoleMessageArgs,
    path,
    redactInlineUrls,
    redactUrl,
    sanitizeBrowserLayerId,
    sanitizeBrowserUserAgent,
    sendEvent() {},
    serialize: (fn) => fn(),
    session: {
      fromPartition(name) {
        partitionCalls.push(name);
        return {};
      },
    },
    state: { browserWindows: new Map() },
    truncateDebugLogBuffer,
    userDataDir: os.tmpdir(),
    validateBrowserSourceUrl,
    webFrameMain: {},
  });
  assert.equal(typeof browserRt.createBrowserVisualLayer, 'function');
  assert.equal(partitionCalls.length, 0);
});

test('LIVE rejects layout changes, FPS increases and stale adaptive requests before SDK calls', async () => {
  const calls = [];
  const state = {activeStreamId:'live',canvasWidth:1080,canvasHeight:1920,canvasFps:30};
  const rpc = require('../app/rpc/stream.js')({state,callMediaSdk:async (method,data)=>calls.push([method,data])});
  const change = rpc['mediasdk.reconfigVideo'];
  const base = {streamId:'live',width:1080,height:1920,fps:30};
  for (const patch of [{width:720,height:1280},{fps:60},{streamId:'old'}]) {
    await assert.rejects(change({...base,...patch}), /active canvas/);
  }
  assert.equal(calls.length,0);
  await change(base);
  assert.deepEqual(calls,[['ls_videoqualitymanager.ReconfigVideoOutput',{...base,reason:'perf',abrStrategy:'{}'}]]);
});
