'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { EventEmitter } = require('node:events');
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
  IPC_CACHE_TAG_IV,
  computeIpcCacheTag,
  browserFrameArtifactFilenames,
  isManagedBrowserFrameFile,
  deleteBrowserFrameFiles,
  cleanupStaleBrowserFrameFiles,
  normalizeConsoleMessageArgs,
  BROWSER_DEBUG_LOG_MAX_BYTES,
  BROWSER_DEBUG_LOG_KEEP_BYTES,
  truncateDebugLogBuffer,
  buildBrowserVisibilityOverrideScript,
  ST_SURFACE_RETRY_COOLDOWN_MS,
  shouldSkipStSurfaceRetry,
  orderVisualIdsTopToBottom,
} = require('../app/protocol_core.js');
const createBrowserSourceRuntime = require('../app/runtime/browser_source.js');
const { ensureProtoJsonPathOrSkip } = require('../test_support/helpers.js');

test('validateBrowserSourceUrl accepts http/https overlay links and rejects unsafe schemes', () => {
  assert.equal(
    validateBrowserSourceUrl('https://sociabuzz.com/user/tribe/alert'),
    'https://sociabuzz.com/user/tribe/alert'
  );
  assert.equal(
    validateBrowserSourceUrl('https://saweria.co/overlays/alert?streamKey=abc123'),
    'https://saweria.co/overlays/alert?streamKey=abc123'
  );
  assert.equal(validateBrowserSourceUrl('http://127.0.0.1:8080/overlay'), 'http://127.0.0.1:8080/overlay');
  assert.equal(validateBrowserSourceUrl('file:///C:/Windows/win.ini'), null);
  assert.equal(validateBrowserSourceUrl('javascript:alert(1)'), null);
  assert.equal(validateBrowserSourceUrl(''), null);
});

test('normalizeConsoleMessageArgs handles legacy positional and modern Electron event shapes', () => {
  const legacy = normalizeConsoleMessageArgs({}, 2, 'Ably reconnecting', 42, 'https://sociabuzz.com/app.js');
  assert.deepEqual(legacy, {
    level: 'warn',
    message: 'Ably reconnecting',
    line: 42,
    sourceId: 'https://sociabuzz.com/app.js',
  });

  const legacyErr = normalizeConsoleMessageArgs({}, 3, 'Uncaught ReferenceError', 0, '');
  assert.deepEqual(legacyErr, {
    level: 'error',
    message: 'Uncaught ReferenceError',
    line: 0,
    sourceId: '',
  });

  const modern = normalizeConsoleMessageArgs({
    level: 'warning',
    message: 'hidden, suara baru ikut muted.',
    lineNumber: 128,
    sourceId: 'https://sociabuzz.com/pro/tribe/alert1/v3',
  });
  assert.deepEqual(modern, {
    level: 'warn',
    message: 'hidden, suara baru ikut muted.',
    line: 128,
    sourceId: 'https://sociabuzz.com/pro/tribe/alert1/v3',
  });

  const modernLineAlias = normalizeConsoleMessageArgs({
    level: 'info',
    message: 'connected',
    line: 7,
    sourceId: 'widget.js',
  });
  assert.deepEqual(modernLineAlias, {
    level: 'info',
    message: 'connected',
    line: 7,
    sourceId: 'widget.js',
  });
});

test('truncateDebugLogBuffer returns null under limit and keeps tail with marker over limit', () => {
  const small = Buffer.from('line1\nline2\n', 'utf8');
  assert.equal(truncateDebugLogBuffer(small, 1024, 256), null);

  const lines = [];
  for (let i = 0; i < 100; i += 1) {
    lines.push(`entry-${String(i).padStart(3, '0')}: payload-data-here`);
  }
  const big = Buffer.from(lines.join('\n') + '\n', 'utf8');
  const trimmed = truncateDebugLogBuffer(big, 512, 200);
  assert.ok(Buffer.isBuffer(trimmed));
  assert.ok(trimmed.length <= 512);
  const text = trimmed.toString('utf8');
  assert.ok(text.startsWith('[log truncated]\n'));
  assert.ok(text.includes('entry-099: payload-data-here'));
  assert.ok(!text.includes('entry-000: payload-data-here'));
});

test('buildBrowserVisibilityOverrideScript overrides visibilityState, hidden, and hasFocus', () => {
  const script = buildBrowserVisibilityOverrideScript();
  assert.ok(script.includes("'visible'"));
  assert.ok(script.includes('visibilitychange'));
  assert.ok(script.includes('hasFocus'));
});

test('sanitizeBrowserLayerId matches exact Rust sanitize_browser_layer_id vectors', () => {
  // Identical vectors are asserted in `crates/studio-app/src/obs_model/mod.rs`.
  const cases = [
    ['browser_1797001119943_1', 'browser_1797001119943_1'],
    ['my-overlay_01', 'my-overlay_01'],
    ['layer with spaces', 'layer_with_spaces'],
    ['héllo 世界 🚀 123', 'h_llo______123'],
    ['', 'browser'],
    ['   ', '___'],
    ['../evil/path?a=1&b=2', '___evil_path_a_1_b_2'],
    [
      'abcdefghijklmnopqrstuvwxyz0123456789_ABCDEFGHIJKLMNOPQRST',
      'abcdefghijklmnopqrstuvwxyz0123456789_ABCDEFGHIJK',
    ],
    ['🔥'.repeat(52), '_'.repeat(48)],
  ];
  for (const [input, expected] of cases) {
    assert.equal(sanitizeBrowserLayerId(input), expected, `mismatch for input ${JSON.stringify(input)}`);
  }
});

test('clampBrowserSourceDimensions supports thin HUD bars, 1080x1920 portrait, and enforces 16..1920 bounds', () => {
  assert.deepEqual(clampBrowserSourceDimensions(1080, 1920), { width: 1080, height: 1920 });
  assert.deepEqual(clampBrowserSourceDimensions(1920, 1920), { width: 1920, height: 1920 });
  assert.deepEqual(clampBrowserSourceDimensions(980, 54), { width: 980, height: 54 });
  assert.deepEqual(clampBrowserSourceDimensions(50, 40), { width: 50, height: 40 });
  assert.deepEqual(clampBrowserSourceDimensions(8, 4), { width: 16, height: 16 });
  assert.deepEqual(clampBrowserSourceDimensions(3840, 2160), { width: 1920, height: 1920 });
  assert.deepEqual(clampBrowserSourceDimensions(0, 0), { width: 800, height: 600 });
});

test('buildSceneLayerSignature changes when browser payload.url changes even if sourceKey is unchanged', () => {
  const base = {
    id: 'browser_1',
    kind: 'browser',
    sourceKey: 'https://sociabuzz.com/initial',
    sourceWidth: 1080,
    sourceHeight: 1920,
    cameraFps: 20,
    payload: { url: 'https://sociabuzz.com/initial', muted: false, customCss: '' },
  };
  const updatedPayloadUrl = {
    ...base,
    payload: { url: 'https://sociabuzz.com/updated', muted: false, customCss: '' },
  };
  assert.notEqual(buildSceneLayerSignature(base), buildSceneLayerSignature(updatedPayloadUrl));
});

test('deleteBrowserFrameFiles and cleanupStaleBrowserFrameFiles only delete managed browser frame files', () => {
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-bframes-'));
  try {
    const frameDir = path.join(tmpRoot, 'browser_frames');
    const outsideFile = path.join(tmpRoot, 'keep_me.txt');
    fs.mkdirSync(frameDir, { recursive: true });
    fs.writeFileSync(outsideFile, 'do not touch');

    const expectedNames = browserFrameArtifactFilenames('browser_1');
    assert.deepEqual(expectedNames, [
      'browser_browser_1_0.png',
      'browser_browser_1_1.png',
      'browser_browser_1_latest.png',
      'browser_browser_1_latest.png.tmp',
      'browser_browser_1_debug.log',
    ]);
    for (const name of expectedNames) {
      fs.writeFileSync(path.join(frameDir, name), 'x');
    }
    fs.writeFileSync(path.join(frameDir, 'browser_other_latest.png'), 'keep');
    fs.writeFileSync(path.join(frameDir, 'unrelated.png'), 'keep');

    const removed = deleteBrowserFrameFiles(frameDir, 'browser_1');
    assert.equal(removed.length, 5);
    for (const name of expectedNames) {
      assert.equal(fs.existsSync(path.join(frameDir, name)), false);
    }
    assert.equal(fs.existsSync(path.join(frameDir, 'browser_other_latest.png')), true);
    assert.equal(fs.existsSync(path.join(frameDir, 'unrelated.png')), true);

    // Age sweep (>7 days): deletes stale managed file, keeps fresh managed file and unrelated files
    const staleManaged = path.join(frameDir, 'browser_old_debug.log');
    const freshManaged = path.join(frameDir, 'browser_other_latest.png');
    const staleUnrelated = path.join(frameDir, 'unrelated.png');
    fs.writeFileSync(staleManaged, 'old log');
    const nowMs = Date.now();
    const tenDaysAgo = new Date(nowMs - 10 * 24 * 60 * 60 * 1000);
    fs.utimesSync(staleManaged, tenDaysAgo, tenDaysAgo);
    fs.utimesSync(staleUnrelated, tenDaysAgo, tenDaysAgo);
    assert.equal(isManagedBrowserFrameFile('browser_old_debug.log'), true);
    assert.equal(isManagedBrowserFrameFile('unrelated.png'), false);

    const sweep = cleanupStaleBrowserFrameFiles(frameDir, nowMs);
    assert.deepEqual(sweep.deleted, ['browser_old_debug.log']);
    assert.equal(fs.existsSync(staleManaged), false);
    assert.equal(fs.existsSync(freshManaged), true);
    assert.equal(fs.existsSync(staleUnrelated), true);
    assert.equal(fs.existsSync(outsideFile), true);
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
});

test('sanitizeBrowserUserAgent removes Electron and app tokens while preserving real Chrome version', () => {
  const spaced =
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) TikTok LIVE Studio/1.41.2 Chrome/118.0.5993.159 Electron/27.3.11 Safari/537.36';
  assert.equal(
    sanitizeBrowserUserAgent(spaced, 'TikTok LIVE Studio'),
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/118.0.5993.159 Safari/537.36'
  );

  const compact =
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) TikTokLIVEStudio/1.41.2 Chrome/120.0.6099.291 Electron/28.2.5 Safari/537.36';
  assert.equal(
    sanitizeBrowserUserAgent(compact, 'TikTok LIVE Studio'),
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.6099.291 Safari/537.36'
  );

  const customApp =
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 MyCustomApp/2.0.0 Chrome/124.0.0.0 Electron/30.0.1 Safari/537.36';
  assert.equal(
    sanitizeBrowserUserAgent(customApp, 'MyCustomApp'),
    'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/124.0.0.0 Safari/537.36'
  );

  assert.equal(sanitizeBrowserUserAgent(''), '');
});

test('isSolidOpaqueWhiteBgra detects full opaque white flash frames and allows transparent or colored overlays', () => {
  const w = 64;
  const h = 48;
  const solidWhite = Buffer.alloc(w * h * 4, 255);
  assert.equal(isSolidOpaqueWhiteBgra(solidWhite, w, h), true);

  const transparent = Buffer.alloc(w * h * 4, 0);
  assert.equal(isSolidOpaqueWhiteBgra(transparent, w, h), false);

  const alertCard = Buffer.alloc(w * h * 4, 0);
  for (let y = 8; y < 40; y += 1) {
    for (let x = 8; x < 56; x += 1) {
      const idx = (y * w + x) * 4;
      alertCard[idx] = 40;
      alertCard[idx + 1] = 220;
      alertCard[idx + 2] = 60;
      alertCard[idx + 3] = 255;
    }
  }
  assert.equal(isSolidOpaqueWhiteBgra(alertCard, w, h), false);
});

test('redactUrl strips query strings, fragments, and credentials while blocking non-http navigation', () => {
  assert.equal(
    redactUrl('https://saweria.co/overlays/alert?streamKey=secret123&color=red#top'),
    'https://saweria.co/overlays/alert'
  );
  assert.equal(
    redactUrl('https://user:pass@sociabuzz.com/pro/tribe/alert1/v3/6995691430?gifActive=1#hash'),
    'https://sociabuzz.com/pro/tribe/alert1/v3/6995691430'
  );
  assert.equal(
    redactUrl('http://127.0.0.1:8080/widget?token=abc'),
    'http://127.0.0.1:8080/widget'
  );
  assert.equal(redactUrl('file:///C:/Users/secret/key.txt?x=1'), 'file:[redacted]');
  assert.equal(redactUrl('javascript:alert(1)'), 'javascript:[redacted]');
  assert.equal(redactUrl('not a url?secret=1'), '[invalid-url]');
  assert.equal(redactUrl(''), '');

  assert.equal(
    redactInlineUrls(
      'Failed loading https://saweria.co/api?streamKey=SUPERSECRET and http://127.0.0.1:3000/a#frag!'
    ),
    'Failed loading https://saweria.co/api and http://127.0.0.1:3000/a'
  );

  assert.equal(isAllowedBrowserNavigationUrl('https://www.youtube.com/embed/abc?enablejsapi=1'), true);
  assert.equal(isAllowedBrowserNavigationUrl('http://127.0.0.1:8080/overlay'), true);
  assert.equal(isAllowedBrowserNavigationUrl('file:///C:/Windows/win.ini'), false);
  assert.equal(isAllowedBrowserNavigationUrl('javascript:void(0)'), false);
  assert.equal(isAllowedBrowserNavigationUrl('ms-msdt:/id'), false);
});

test('createBrowserSourceRuntime executes dom-ready, did-finish-load, subframe, paint, and shutdown cleanly', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-browser-runtime-'));
  try {
    let shuttingDownFlag = false;
    const sdkCalls = [];
    const events = [];
    const createdWindows = [];

    class MockBrowserWindow {
      constructor(opts) {
        this.opts = opts;
        this.destroyed = false;
        this.loadedUrl = '';
        this.startPaintingCount = 0;
        this.insertedCss = [];
        this.execScripts = [];
        const wc = new EventEmitter();
        wc.session = {
          getUserAgent: () =>
            'Mozilla/5.0 Chrome/120.0.0.0 Electron/28.0.0 TikTok LIVE Studio/1.41.2 Safari/537.36',
        };
        wc.setBackgroundThrottling = () => {};
        wc.id = createdWindows.length + 1;
        wc.startCapture = options => { this.capture = options; };
        wc.stopCapture = () => { this.capture = null; };
        wc.setWindowOpenHandler = (fn) => {
          this.windowOpenHandler = fn;
        };
        wc.getUserAgent = () => wc.session.getUserAgent();
        wc.setUserAgent = (ua) => {
          this.userAgent = ua;
        };
        wc.setFrameRate = (fps) => {
          this.frameRate = fps;
        };
        wc.setAudioMuted = (muted) => {
          this.muted = muted;
        };
        wc.startPainting = () => {
          this.startPaintingCount += 1;
        };
        wc.executeJavaScript = async (code) => {
          this.execScripts.push(code);
          if (code === 'window.__ttlEnumerateCams()') {
            return [
              { deviceId: 'mf_c920', label: 'HD Pro Webcam C920 (046d:082d)' },
              { deviceId: 'mf_iriun_1', label: 'Iriun Webcam' },
            ];
          }
          if (String(code).startsWith('window.__ttlStartCam(')) {
            return { ok: true, width: 1280, height: 720 };
          }
          return { before: 'visible', after: 'visible', hidden: false, hasFocus: true };
        };
        wc.insertCSS = async (css) => {
          this.insertedCss.push(css);
        };
        wc.getURL = () => this.loadedUrl;
        wc.capturePage = async () => ({
          isEmpty: () => false,
          getSize: () => ({ width: 32, height: 32 }),
          toBitmap: () => Buffer.alloc(32 * 32 * 4, 255), // initial solid white flash -> should be skipped
          toPNG: () => Buffer.from('WHITE_SHOULD_SKIP'),
        });
        this.webContents = wc;
        createdWindows.push(this);
      }
      isDestroyed() {
        return this.destroyed;
      }
      destroy() {
        this.destroyed = true;
      }
      setContentSize(width, height) {
        this.contentSize = [width, height];
      }
      async loadURL(url) {
        this.loadedUrl = url;
        if (String(url).startsWith('http://127.0.0.1:')) {
          const resp = await fetch(url);
          this.fetchedLocalHtmlStatus = resp.status;
          this.fetchedLocalHtmlBody = await resp.text();
        }
      }
    }

    const subframeScripts = [];
    const webFrameMain = {
      fromId: () => ({
        url: 'https://www.youtube.com/embed/abc?token=topsecret',
        isDestroyed: () => false,
        executeJavaScript: async (code) => {
          subframeScripts.push(code);
          return { before: 'hidden', after: 'visible', hidden: false, hasFocus: true };
        },
      }),
    };

    const state = { browserWindows: new Map() };
    const context = {
      BROWSER_DEBUG_LOG_KEEP_BYTES,
      BROWSER_DEBUG_LOG_MAX_BYTES,
      BROWSER_PREVIEW_MIN_INTERVAL_MS: 0,
      BROWSER_SOURCE_PARTITION: 'persist:browser-sources',
      BrowserWindow: MockBrowserWindow,
      app: { getName: () => 'TikTok LIVE Studio' },
      appDir: path.join(__dirname, '..', 'app'),
      buildBrowserVisibilityOverrideScript,
      buildVisualUniAttrFromLayer: () => ({}),
      callMediaSdk: async (method, params) => {
        sdkCalls.push({ method, params });
        if (method === 'ls_browser.Create') return { visualId: 'video', sourceId: 'native' };
        if (method === 'ls_image.Create') return { visualId: 'vis_browser_1', sourceId: 'blank' };
        if (method === 'ls_source.CreateSource') return { sourceId: 'alert' };
        return { ok: true };
      },
      serialize: change => change(),
      clampBrowserSourceDimensions,
      deleteBrowserFrameFiles,
      fs,
      isAllowedBrowserNavigationUrl,
      isShuttingDown: () => shuttingDownFlag,
      isSolidOpaqueWhiteBgra,
      normalizeConsoleMessageArgs,
      path,
      redactInlineUrls,
      redactUrl,
      sanitizeBrowserLayerId,
      sanitizeBrowserUserAgent,
      sendEvent: (name, data) => events.push({ name, data }),
      session: {},
      state,
      truncateDebugLogBuffer,
      userDataDir: tmpRoot,
      validateBrowserSourceUrl,
      webFrameMain,
    };
    const runtime = createBrowserSourceRuntime(context);

    const created = await runtime.createBrowserVisualLayer(
      { id: 'browser_test_1', sourceWidth: 1080, sourceHeight: 1920, cameraFps: 20 },
      { url: 'https://sociabuzz.com/pro/tribe/alert1/v3/12345?secret=tok#frag', muted: false, customCss: '' },
      720,
      1280,
      60
    );
    assert.equal(created.visualId, 'vis_browser_1');
    assert.equal(createdWindows.length, 1);
    const win = createdWindows[0];
    assert.equal(win.opts.webPreferences.sandbox, true);
    assert.equal(win.opts.webPreferences.contextIsolation, true);
    assert.equal(win.opts.webPreferences.nodeIntegration, false);
    assert.equal(win.opts.webPreferences.partition, 'persist:browser-sources');

    win.webContents.emit('dom-ready');
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(win.startPaintingCount, 1);

    win.webContents.emit('did-frame-finish-load', {}, false, 1, 2);
    win.webContents.emit('did-finish-load');
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(subframeScripts.length, 1);
    assert.deepEqual(win.contentSize, [1080, 1920]);
    assert.equal(sdkCalls.some(c => c.method === 'ls_layer.UpdateLayerSource'), false);

    // Emit a real non-white overlay paint frame
    const alertPng = Buffer.from('FAKE_OVERLAY_PNG_PAYLOAD');
    const transparentBgra = Buffer.alloc(32 * 32 * 4, 0);
    win.webContents.emit('paint', {}, {}, {
      isEmpty: () => false,
      getSize: () => ({ width: 32, height: 32 }),
      toBitmap: () => transparentBgra,
      resize: ({ width, height }) => ({
        toPNG: () => {
          assert.deepEqual([width, height], [1080, 1920]);
          return alertPng;
        },
      }),
    });
    await new Promise((r) => setTimeout(r, 20));

    const boxes = () => events.filter(e => e.name === 'browser.bounds').map(e => e.data);
    t.mock.timers.tick(250);
    assert.deepEqual(boxes(), [{ layerId: 'browser_test_1', bounds: [0, 0, 0, 0] }]);
    const swaps = () => sdkCalls.filter(c => c.method === 'ls_layer.UpdateLayerSource');
    assert.deepEqual(swaps().map(c => c.params), [{ layerId: 'vis_browser_1', targetSourceId: 'alert' }]);
    assert.deepEqual(sdkCalls.at(-1).params.sourceIds, ['blank']);
    const latestPath = path.join(tmpRoot, 'browser_frames', 'browser_browser_test_1_latest.png');
    assert.deepEqual(fs.readFileSync(latestPath), alertPng);

    // Debug log must redact query strings & fragments on both main URL and subframe URL
    const debugLogPath = path.join(tmpRoot, 'browser_frames', 'browser_browser_test_1_debug.log');
    const logger = state.browserWindows.get('browser_test_1');
    logger.logDebug('batch sentinel');
    assert.ok(!fs.readFileSync(debugLogPath, 'utf8').includes('batch sentinel'));
    logger.flushDebug();
    const debugLog = fs.readFileSync(debugLogPath, 'utf8');
    assert.ok(debugLog.includes('batch sentinel'));
    assert.equal(debugLog.includes('secret=tok'), false);
    assert.equal(debugLog.includes('token=topsecret'), false);
    assert.equal(debugLog.includes('skipped initial solid-white flash'), true);
    assert.equal(debugLog.includes('paint #1 32x32'), true);

    // Once shuttingDown flips true, all callbacks must cleanly no-op without throwing
    shuttingDownFlag = true;
    win.webContents.emit('did-frame-finish-load', {}, false, 1, 2);
    win.webContents.emit('did-finish-load');
    win.webContents.emit('paint', {}, {}, {
      isEmpty: () => false,
      getSize: () => ({ width: 32, height: 32 }),
      toBitmap: () => transparentBgra,
      toPNG: () => Buffer.from('AFTER_SHUTDOWN_SHOULD_NOT_WRITE'),
    });
    await new Promise((r) => setTimeout(r, 20));
    assert.equal(swaps().length, 1);

    runtime.destroyBrowserSource('browser_test_1', { deleteFiles: true });
    assert.equal(fs.existsSync(latestPath), false);
    assert.equal(fs.existsSync(debugLogPath), false);
    assert.deepEqual(
      events.filter((e) => e.name === 'browser.status').map((e) => e.data.state),
      ['loading', 'closed']
    );
    assert.equal(events.filter((e) => e.name === 'bridge.warn').length, 0);

    // A repaired engine must stream frames to the visual without creating an
    // image layer or calling toPNG on every paint. Removing it must stop capture.
    shuttingDownFlag = false;
    const appDir = path.join(tmpRoot, 'resources', 'app');
    const plugin = path.join(appDir, 'electron/sdk/lib/MediaSDK_V2/plugins/browser_visual_source.dll');
    fs.mkdirSync(path.dirname(plugin), { recursive: true });
    fs.writeFileSync(plugin, 'plugin');
    fs.writeFileSync(path.join(tmpRoot, 'capture_service_client.dll'), 'client');
    state.mediaServerPid = 741;
    let connectedPid;
    const native = createBrowserSourceRuntime({
      ...context, appDir, electron: { webContents: {
        captureServiceName: () => 'service',
        setupCaptureService: (pid, ready) => { connectedPid = pid; ready(); },
        isCaptureServiceAlive: () => connectedPid === state.mediaServerPid,
      } },
    });
    const video = await native.createBrowserVisualLayer(
      { id: 'web_video', sourceWidth: 1920, sourceHeight: 1080, cameraFps: 60 },
      { url: 'https://example.org/stream', muted: true }, 1920, 1080, 60
    );
    const player = createdWindows.at(-1);
    assert.equal(video.visualId, 'video');
    assert.equal(player.muted, true);
    assert.equal(player.opts.webPreferences.backgroundThrottling, false);
    assert.equal(player.capture.frame_rate, 60);
    assert.deepEqual([player.capture.width, player.capture.height], [1920, 1080]);
    assert.equal(sdkCalls.at(-1).params.createParam.deviceId, player.webContents.id);
    player.webContents.emit('did-finish-load');
    player.webContents.emit('paint', {}, {}, { isEmpty: () => false, toPNG: () => alertPng });
    assert.equal(fs.existsSync(path.join(tmpRoot, 'browser_frames', 'browser_web_video_latest.png')), false);
    assert.equal(swaps().length, 1);
    // A native layer with auto-crop off still follows each new media share.
    const sample = Buffer.alloc(480 * 270 * 4);
    player.webContents.capturePage = async () => ({
      isEmpty: () => false,
      getSize: () => ({ width: 1920, height: 1080 }),
      resize: ({ width, height }) => {
        assert.deepEqual([width, height], [480, 270]);
        return { toBitmap: () => sample };
      },
    });
    const tick = async () => { t.mock.timers.tick(250); await new Promise(setImmediate); };
    const pixel = (x, y, alpha) => { sample[(y * 480 + x) * 4 + 3] = alpha; };
    pixel(0, 269, 8); // faint shadow outside the donation
    pixel(120, 0, 255);
    pixel(359, 53, 255);
    await tick();
    assert.deepEqual(boxes().at(-1), { layerId: 'web_video', bounds: [0.25, 0, 0.75, 0.2] });
    await tick();
    assert.equal(boxes().length, 2);
    sample.fill(0);
    pixel(192, 135, 255);
    pixel(287, 161, 255);
    await tick();
    assert.deepEqual(boxes().at(-1).bounds, [0.4, 0.5, 0.6, 0.6]);
    sample.fill(0);
    await tick();
    assert.deepEqual(boxes().at(-1).bounds, [0, 0, 0, 0]);
    sample.fill(255);
    await tick();
    assert.deepEqual(boxes().at(-1).bounds, [0, 0, 1, 1]);
    assert.equal(fs.existsSync(path.join(tmpRoot, 'browser_frames', 'browser_web_video_latest.png')), false);
    const setSampling = require('../app/rpc/scene.js')({ state })['mediasdk.setEditorSampling'];
    let reads = 0;
    const capturePage = player.webContents.capturePage;
    player.webContents.capturePage = async () => { reads++; return capturePage(); };
    await setSampling({ seq: 2, interval: 0 });
    await setSampling({ seq: 1, interval: 250 });
    for (let i = 0; i < 8; i++) await tick();
    assert.equal(reads, 0);
    assert.equal(player.capture.frame_rate, 60);
    await setSampling({ seq: 3, interval: 1000 });
    for (let i = 0; i < 4; i++) await tick();
    assert.equal(reads, 1);
    await setSampling({ seq: 4, interval: 500 });
    await tick();
    await tick();
    assert.equal(reads, 2);
    await setSampling({ seq: 5, interval: 250 });
    await tick();
    assert.equal(reads, 3);
    native.destroyBrowserSource('web_video');
    await tick();
    assert.equal(reads, 3);
    assert.equal(player.capture, null);
    assert.equal(player.destroyed, true);
    state.mediaServerPid = 884;
    const reconnected = await native.createBrowserVisualLayer(
      { id: 'reconnect', sourceWidth: 1080, sourceHeight: 1920, cameraFps: 30 },
      { url: 'https://example.org/stream' }, 1080, 1920, 30
    );
    assert.equal(reconnected.backend, 'ls_browser');
    assert.equal(connectedPid, 884);
    native.destroyBrowserSource('reconnect');

    // Chromium MediaFoundation camera fallback for Iriun Webcam (FORMAT_VideoInfo2)
    state.visualLayerMap = new Map();
    const iriunLayer = {
      id: 'cam_iriun',
      name: 'Iriun Webcam',
      kind: 'camera',
      sourceWidth: 1920,
      sourceHeight: 1080,
      cameraFps: 30,
    };
    const iriunCam = await native.createChromiumCameraVisualLayer(
      iriunLayer,
      { id: '@device:pnp:iriun', name: 'Iriun Webcam' },
      1920,
      1080,
      60
    );
    const camWin = createdWindows.at(-1);
    assert.equal(iriunCam.backend, 'ls_browser');
    assert.equal(iriunCam.method, 'camera_mf');
    assert.equal(iriunCam.sourceWidth, 1280);
    assert.equal(iriunCam.sourceHeight, 720);
    assert.equal(camWin.fetchedLocalHtmlStatus, 200);
    assert.match(camWin.fetchedLocalHtmlBody, /__ttlStartCam/);
    // Ephemeral 127.0.0.1 server must close immediately after loadURL
    await assert.rejects(() => fetch(camWin.loadedUrl));
    assert.deepEqual(camWin.contentSize, [1280, 720]);
    assert.equal(camWin.opts.webPreferences.partition, 'camera-capture');
    assert.equal(camWin.capture.frame_rate, 30);

    // Live phone connection / orientation resize in Iriun updates viewport & MediaSDK transform
    state.visualLayerMap.set('cam_iriun', {
      visualId: iriunCam.visualId,
      kind: 'camera',
      backend: 'ls_browser',
      method: 'camera_mf',
      sourceWidth: 1280,
      sourceHeight: 720,
      layer: iriunLayer,
    });
    camWin.webContents.emit('console-message', {}, 0, '__TTL_CAM_RESIZE__:1080x1920', 1, '');
    assert.deepEqual(camWin.contentSize, [1080, 1920]);
    assert.equal(state.visualLayerMap.get('cam_iriun').sourceWidth, 1080);
    assert.equal(state.visualLayerMap.get('cam_iriun').sourceHeight, 1920);
    assert.equal(
      events.some(
        (e) =>
          e.name === 'mediasdk.layerUpdated' &&
          e.data.id === 'cam_iriun' &&
          e.data.sourceWidth === 1080 &&
          e.data.sourceHeight === 1920
      ),
      true
    );

    native.destroyBrowserSource('cam_iriun');
    assert.equal(
      camWin.execScripts.some((s) => s.includes('__ttlStopCam')),
      true
    );
    assert.equal(camWin.capture, null);
    assert.equal(camWin.destroyed, true);
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
});

test('shouldSkipStSurfaceRetry enforces cooldown for repeated headless STService timeouts', () => {
  const t0 = 1_700_000_000_000;
  assert.equal(shouldSkipStSurfaceRetry('', 0, '1:1920x1080', t0), false);
  assert.equal(shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1920x1080', t0 + 1000), true);
  assert.equal(
    shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1920x1080', t0 + ST_SURFACE_RETRY_COOLDOWN_MS - 1),
    true
  );
  assert.equal(
    shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1920x1080', t0 + ST_SURFACE_RETRY_COOLDOWN_MS),
    false
  );
  // Different canvas resolution or previewId must still attempt once
  assert.equal(shouldSkipStSurfaceRetry('1:1920x1080', t0, '1:1080x1920', t0 + 1000), false);
  assert.equal(shouldSkipStSurfaceRetry('1:1920x1080', t0, '2:1920x1080', t0 + 1000), false);
});

test('pure protocol payload builders execute without main-bundle.js (catches missing cross-module helpers)', () => {
  const audioParam = buildAudioSettingParam({
    volume: 1.5,
    muted: false,
    syncOffsetMs: 120,
    mono: true,
    balance: -0.25,
    monitorType: 2,
  });
  assert.equal(audioParam.volume, 1.5);
  assert.equal(audioParam.balanceing, 0.375);
  assert.equal(audioParam.syncOffset, 120);
  assert.equal(audioParam.downMixMono, true);

  const fav = buildFavCreateParam({ mediaPath: 'C:\\video.mp4', mediaVolume: 0.8, mediaLoop: true });
  assert.equal(fav.materialParam.path, 'C:\\video.mp4');
  assert.equal(fav.audioSetting.volume, 0.8);

  const rec = buildRecordStreamConfig({
    streamId: 'rec_1',
    outputPath: 'C:\\out.mp4',
    width: 1920,
    height: 1080,
  });
  assert.equal(rec.streamConfig.streamId, 'rec_1');

  const flt = buildVisualFilterPayload({ kind: 'chroma_key', similarity: 40, opacity: 90 });
  assert.ok(flt && flt.filterType === VISUAL_FILTER_TYPE.VISUAL_FILTER_CHROMA_KEY);

  const tr = buildCanvasTransitionFilterPayload({ kind: 'fade', durationMs: 300 });
  assert.ok(tr && typeof tr === 'object');
});

test('all bridge/app JS modules have zero undeclared cross-module symbol references', () => {
  const appDir = path.join(__dirname, '..', 'app');
  const jsFiles = [];
  const walk = (d) => {
    for (const ent of fs.readdirSync(d, { withFileTypes: true })) {
      if (ent.name === 'node_modules') continue;
      const full = path.join(d, ent.name);
      if (ent.isDirectory()) walk(full);
      else if (ent.name.endsWith('.js') && ent.name !== 'browser_source_preload.js') {
        jsFiles.push(full);
      }
    }
  };
  walk(appDir);

  const stripNonCode = (src) => {
    let out = '';
    for (let i = 0; i < src.length; ) {
      const c = src[i];
      const next = src[i + 1];
      if (c === '/' && next === '/') {
        while (i < src.length && src[i] !== '\n') { out += ' '; i += 1; }
        continue;
      }
      if (c === '/' && next === '*') {
        out += '  '; i += 2;
        while (i < src.length && !(src[i] === '*' && src[i + 1] === '/')) {
          out += src[i] === '\n' ? '\n' : ' '; i += 1;
        }
        if (i < src.length) { out += '  '; i += 2; }
        continue;
      }
      if (c === "'" || c === '"') {
        const q = c; out += ' '; i += 1;
        while (i < src.length && src[i] !== q) {
          if (src[i] === '\\') { out += '  '; i += 2; continue; }
          out += src[i] === '\n' ? '\n' : ' '; i += 1;
        }
        if (i < src.length) { out += ' '; i += 1; }
        continue;
      }
      if (c === '`') {
        out += ' '; i += 1;
        while (i < src.length && src[i] !== '`') {
          if (src[i] === '\\') { out += '  '; i += 2; continue; }
          if (src[i] === '$' && src[i + 1] === '{') {
            out += '  '; i += 2;
            let depth = 1;
            while (i < src.length && depth > 0) {
              if (src[i] === '{') depth += 1;
              else if (src[i] === '}') {
                depth -= 1;
                if (depth === 0) { out += ' '; i += 1; break; }
              }
              if (src[i] === "'" || src[i] === '"') {
                const q2 = src[i]; out += ' '; i += 1;
                while (i < src.length && src[i] !== q2) {
                  if (src[i] === '\\') { out += '  '; i += 2; continue; }
                  out += src[i] === '\n' ? '\n' : ' '; i += 1;
                }
                if (i < src.length) { out += ' '; i += 1; }
                continue;
              }
              out += src[i]; i += 1;
            }
            continue;
          }
          out += src[i] === '\n' ? '\n' : ' '; i += 1;
        }
        if (i < src.length) { out += ' '; i += 1; }
        continue;
      }
      if (c === '/' && next !== '/' && next !== '*') {
        const prevTrim = out.trimEnd();
        const prevCh = prevTrim[prevTrim.length - 1] || '';
        const prevWordM = prevTrim.match(/([A-Za-z_$][A-Za-z0-9_$]*)$/);
        const prevWord = prevWordM ? prevWordM[1] : '';
        if (
          !prevCh ||
          '(=,[!&|?:;{}\n'.includes(prevCh) ||
          ['return', 'case', 'throw', 'typeof', 'void', 'in', 'of', 'new', 'else', 'do'].includes(prevWord)
        ) {
          out += ' '; i += 1;
          let inClass = false;
          while (i < src.length && (inClass || src[i] !== '/')) {
            if (src[i] === '\\') { out += '  '; i += 2; continue; }
            if (src[i] === '[') inClass = true;
            else if (src[i] === ']') inClass = false;
            if (src[i] === '\n') break;
            out += ' '; i += 1;
          }
          if (i < src.length && src[i] === '/') { out += ' '; i += 1; }
          while (i < src.length && /[a-z]/i.test(src[i])) { out += ' '; i += 1; }
          continue;
        }
      }
      out += c; i += 1;
    }
    return out;
  };

  const collectLocalDecls = (code) => {
    const decl = new Set();
    for (const m of code.matchAll(/\b(?:function\*?|class|const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)/g)) {
      decl.add(m[1]);
    }
    for (const m of code.matchAll(/\b(?:const|let|var)\s*\{([\s\S]*?)\}\s*=/g)) {
      for (const part of m[1].split(',')) {
        const name = part.split('=')[0].trim().split(':').pop().trim().replace(/^\.\.\./, '');
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) decl.add(name);
      }
    }
    for (const m of code.matchAll(/\b(?:const|let|var)\s*\[([\s\S]*?)\]\s*=/g)) {
      for (const part of m[1].split(',')) {
        const name = part.split('=')[0].trim().replace(/^\.\.\./, '');
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) decl.add(name);
      }
    }
    for (const m of code.matchAll(/(?:function\s*\w*\s*|catch\s*|\b[A-Za-z_$][A-Za-z0-9_$]*\s*)\(([^()]*)\)\s*\{/g)) {
      for (const id of m[1].matchAll(/[A-Za-z_$][A-Za-z0-9_$]*/g)) decl.add(id[0]);
    }
    for (const m of code.matchAll(/function\s*\w*\s*\(\s*\{([\s\S]*?)\}\s*=\s*\{\}\s*\)/g)) {
      for (const part of m[1].split(',')) {
        const name = part.split('=')[0].trim().split(':').pop().trim().replace(/^\.\.\./, '');
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(name)) decl.add(name);
      }
    }
    for (const m of code.matchAll(/\(([^()]*)\)\s*=>/g)) {
      for (const id of m[1].matchAll(/[A-Za-z_$][A-Za-z0-9_$]*/g)) decl.add(id[0]);
    }
    for (const m of code.matchAll(/\b([A-Za-z_$][A-Za-z0-9_$]*)\s*=>/g)) decl.add(m[1]);
    for (const m of code.matchAll(/\bfor\s*\(\s*(?:const|let|var)\s+([^;()]+?)\s+(?:of|in)\b/g)) {
      for (const id of m[1].matchAll(/[A-Za-z_$][A-Za-z0-9_$]*/g)) decl.add(id[0]);
    }
    return decl;
  };

  // Collect every top-level function/const/let symbol defined across all bridge/app modules
  const repoCrossSymbols = new Set();
  const parsedFiles = jsFiles.map((full) => {
    const rel = path.relative(appDir, full);
    const code = stripNonCode(fs.readFileSync(full, 'utf8'));
    const decl = collectLocalDecls(code);
    for (const m of code.matchAll(/^(?:\s{0,2})(?:async\s+function|function|const|let)\s+([A-Za-z_$][A-Za-z0-9_$]*)/gm)) {
      if (m[1].length >= 3) repoCrossSymbols.add(m[1]);
    }
    return { rel, code, decl };
  });

  // Always include key Node/Electron/bridge symbols that must be imported or injected via ctx
  for (const s of [
    'fs', 'http', 'https', 'net', 'tls', 'os', 'path', 'crypto', 'execFile',
    'electron', 'app', 'session', 'BrowserWindow', 'nativeImage', 'webFrameMain',
    'shuttingDown', 'userDataDir', 'state', 'clampFinite',
  ]) {
    repoCrossSymbols.add(s);
  }

  for (const { rel, code, decl } of parsedFiles) {
    const missing = [];
    for (const sym of repoCrossSymbols) {
      if (decl.has(sym)) continue;
      const re = new RegExp(`(?<![.\\w$])${sym}\\b(?!\\s*:)`, 'g');
      let m;
      while ((m = re.exec(code)) !== null) {
        // Skip object method declarations like `sym(...) {`
        const after = code.slice(m.index + sym.length, m.index + sym.length + 40).trimStart();
        const before = code.slice(Math.max(0, m.index - 10), m.index).trimEnd();
        const prevCh = before[before.length - 1] || '';
        if (/^\([^()]*\)\s*\{/.test(after) && (prevCh === '{' || prevCh === ',' || prevCh === '}')) {
          continue;
        }
        missing.push(sym);
        break;
      }
    }
    assert.deepEqual(missing, [], `${rel} references cross-module symbols without declaring/importing them`);
  }
});

test('bridge.js passes every ctx key required by runtime/* and rpc/* with no undeclared bridge globals', () => {
  const appDir = path.join(__dirname, '..', 'app');
  const bridgeSrc = fs.readFileSync(path.join(appDir, 'bridge.js'), 'utf8');

  const extractCtxKeys = (src) => {
    const m = src.match(/const\s*\{([\s\S]*?)\}\s*=\s*ctx;/);
    return m ? m[1].split(',').map((s) => s.split(':')[0].trim()).filter(Boolean) : [];
  };

  const extractPassedKeys = (fnOrVarRegex) => {
    const m = bridgeSrc.match(fnOrVarRegex);
    assert.ok(m, `Expected wiring block matching ${fnOrVarRegex} in bridge.js`);
    return new Set(
      m[1]
        .split('\n')
        .map((line) => line.replace(/\/\/.*$/, '').trim())
        .filter(Boolean)
        .map((line) => line.split(':')[0].replace(/,$/, '').trim())
        .filter(Boolean)
    );
  };

  const runtimeChecks = [
    ['runtime/net_auth.js', /createNetAuthRuntime\(\{([\s\S]*?)\}\);/],
    ['runtime/live_im.js', /createLiveImRuntime\(\{([\s\S]*?)\}\);/],
    ['runtime/browser_source.js', /createBrowserSourceRuntime\(\{([\s\S]*?)\}\);/],
  ];
  for (const [rel, re] of runtimeChecks) {
    const src = fs.readFileSync(path.join(appDir, rel), 'utf8');
    const passed = extractPassedKeys(re);
    const missing = extractCtxKeys(src).filter((k) => !passed.has(k));
    assert.deepEqual(missing, [], `${rel} missing ctx keys from bridge.js`);
  }

  const rpcPassed = extractPassedKeys(/const rpcCtx = \{([\s\S]*?)\};/);
  for (const f of fs.readdirSync(path.join(appDir, 'rpc'))) {
    if (!f.endsWith('.js')) continue;
    const src = fs.readFileSync(path.join(appDir, 'rpc', f), 'utf8');
    const missing = extractCtxKeys(src).filter((k) => !rpcPassed.has(k));
    assert.deepEqual(missing, [], `rpc/${f} missing ctx keys from bridge.js rpcCtx`);
  }

  // Guard against bridge.js module-level bindings accidentally referenced without ctx injection
  const guardedBridgeSymbols = [
    'shuttingDown',
    'net',
    'tls',
    'fs',
    'http',
    'https',
    'os',
    'path',
    'crypto',
    'execFile',
    'electron',
    'app',
    'session',
    'BrowserWindow',
    'nativeImage',
    'webFrameMain',
    'userDataDir',
    'appDir',
    'state',
    'mediaClient',
    'protoCodec',
    'sendEvent',
    'debugBridgeCatch',
    'callMediaSdk',
    'destroyBrowserSource',
    'destroyAllBrowserSources',
    'createBrowserVisualLayer',
  ];
  const moduleFiles = [
    'runtime/net_auth.js',
    'runtime/live_im.js',
    'runtime/browser_source.js',
    ...fs
      .readdirSync(path.join(appDir, 'rpc'))
      .filter((f) => f.endsWith('.js'))
      .map((f) => `rpc/${f}`),
  ];
  for (const rel of moduleFiles) {
    const src = fs.readFileSync(path.join(appDir, rel), 'utf8');
    const stripped = src
      .replace(/\/\*[\s\S]*?\*\//g, ' ')
      .replace(/\/\/[^\n]*/g, ' ')
      .replace(/'(?:\\.|[^'\\])*'/g, "''")
      .replace(/"(?:\\.|[^"\\])*"/g, '""')
      .replace(/`(?:\\.|[^`\\])*`/g, '``');
    const declared = new Set(extractCtxKeys(src));
    for (const m of stripped.matchAll(
      /\b(?:const|let|var|async\s+function|function)\s+([A-Za-z_$][A-Za-z0-9_$]*)/g
    )) {
      declared.add(m[1]);
    }
    for (const m of stripped.matchAll(/const\s*\{([^{}]+)\}\s*=\s*require\(/g)) {
      for (const part of m[1].split(',')) {
        const k = part.split(':').pop().trim().split('=')[0].trim();
        if (k) declared.add(k);
      }
    }
    const leaked = [];
    for (const sym of guardedBridgeSymbols) {
      if (declared.has(sym)) continue;
      const re = new RegExp(`(?<![.\\w$])${sym}\\b(?!\\s*:)`, 'g');
      if (re.test(stripped)) {
        leaked.push(sym);
      }
    }
    assert.deepEqual(leaked, [], `${rel} references bridge.js symbols without ctx injection`);
  }
});

test('computeIpcCacheTag produces deterministic 64-bit hex tags from IPC_CACHE_TAG_IV', () => {
  assert.equal(Object.isFrozen(IPC_CACHE_TAG_IV), true);
  assert.deepEqual(
    IPC_CACHE_TAG_IV,
    [0x26b303c0, 0xdcf44ba3, 0xfeee005c, 0x6ce50f32, 0xe6f94ecb, 0x7ae12b10, 0x872ab5c9, 0xe773fabf]
  );
  assert.equal(computeIpcCacheTag(''), 'aad743eca3d5972b');
  assert.equal(computeIpcCacheTag(null), 'aad743eca3d5972b');
  assert.equal(
    computeIpcCacheTag('browser:https://example.com/overlay:1920x1080'),
    '1e831d6be7736279'
  );
  assert.equal(
    computeIpcCacheTag(Buffer.from('browser:https://example.com/overlay:1920x1080', 'utf8')),
    '1e831d6be7736279'
  );
  const sigA = buildSceneLayerSignature({
    kind: 'browser',
    sourceKey: 'https://example.com/widget',
    sourceWidth: 800,
    sourceHeight: 600,
  });
  const sigB = buildSceneLayerSignature({
    kind: 'browser',
    sourceKey: 'https://example.com/widget?v=2',
    sourceWidth: 800,
    sourceHeight: 600,
  });
  assert.notEqual(computeIpcCacheTag(sigA), computeIpcCacheTag(sigB));
});

test('browser_source pure sampling, preview refresh, and retryable rename helpers enforce bounds', () => {
  const {
    resolveBrowserSampleIntervalMs,
    shouldWriteAutoFitPreview,
    isRetryableRenameError,
    AUTO_FIT_PREVIEW_REFRESH_MS,
  } = createBrowserSourceRuntime;

  // editorSampleMs === 0 always stops sampling, even when autoFit is enabled
  assert.equal(resolveBrowserSampleIntervalMs(0, true), 0);
  assert.equal(resolveBrowserSampleIntervalMs(0, false), 0);
  assert.equal(resolveBrowserSampleIntervalMs(-100, true), 0);
  // autoFit respects slower editorSampleMs (500 / 1000) and floors at 250 ms
  assert.equal(resolveBrowserSampleIntervalMs(250, true), 250);
  assert.equal(resolveBrowserSampleIntervalMs(500, true), 500);
  assert.equal(resolveBrowserSampleIntervalMs(1000, true), 1000);
  assert.equal(resolveBrowserSampleIntervalMs(100, true), 250);
  assert.equal(resolveBrowserSampleIntervalMs(undefined, true), 250);
  assert.equal(resolveBrowserSampleIntervalMs(undefined, false), 250);

  // Preview write gating: first write, bounds change, or dirty always writes
  assert.equal(
    shouldWriteAutoFitPreview({
      bounds: [0, 0, 0, 0],
      boundsChanged: false,
      previewDirty: false,
      lastPreviewWriteAt: 0,
      nowMs: 1000,
    }),
    true
  );
  // Unchanged transparent frame [0,0,0,0] never triggers periodic PNG writes
  assert.equal(
    shouldWriteAutoFitPreview({
      bounds: [0, 0, 0, 0],
      boundsChanged: false,
      previewDirty: false,
      lastPreviewWriteAt: 1000,
      nowMs: 1000 + AUTO_FIT_PREVIEW_REFRESH_MS * 5,
    }),
    false
  );
  // Bounds change to transparent clears old alert immediately
  assert.equal(
    shouldWriteAutoFitPreview({
      bounds: [0, 0, 0, 0],
      boundsChanged: true,
      previewDirty: false,
      lastPreviewWriteAt: 1000,
      nowMs: 1250,
    }),
    true
  );
  // Unchanged visible overlay writes at most once per AUTO_FIT_PREVIEW_REFRESH_MS (~2s)
  assert.equal(
    shouldWriteAutoFitPreview({
      bounds: [0.2, 0.2, 0.8, 0.8],
      boundsChanged: false,
      previewDirty: false,
      lastPreviewWriteAt: 1000,
      nowMs: 1000 + AUTO_FIT_PREVIEW_REFRESH_MS - 1,
    }),
    false
  );
  assert.equal(
    shouldWriteAutoFitPreview({
      bounds: [0.2, 0.2, 0.8, 0.8],
      boundsChanged: false,
      previewDirty: false,
      lastPreviewWriteAt: 1000,
      nowMs: 1000 + AUTO_FIT_PREVIEW_REFRESH_MS,
    }),
    true
  );

  // EPERM/EBUSY detection for single rename retry
  assert.equal(isRetryableRenameError(Object.assign(new Error('nope'), { code: 'EPERM' })), true);
  assert.equal(isRetryableRenameError(Object.assign(new Error('busy'), { code: 'EBUSY' })), true);
  assert.equal(isRetryableRenameError(new Error('EPERM: operation not permitted, rename')), true);
  assert.equal(isRetryableRenameError(Object.assign(new Error('missing'), { code: 'ENOENT' })), false);
});

test('auto-fit native browser source honors editorSampleMs, skips redundant toPNG, never overlaps writes, retries EPERM once, and rate-limits logs', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval', 'setTimeout', 'Date'] });
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-browser-autofit-'));
  try {
    const appDir = path.join(tmpRoot, 'resources', 'app');
    const plugin = path.join(appDir, 'electron/sdk/lib/MediaSDK_V2/plugins/browser_visual_source.dll');
    fs.mkdirSync(path.dirname(plugin), { recursive: true });
    fs.writeFileSync(plugin, 'plugin');
    fs.writeFileSync(path.join(tmpRoot, 'capture_service_client.dll'), 'client');

    let captureCount = 0;
    let toPngCount = 0;
    const sample = Buffer.alloc(480 * 270 * 4, 0);
    const setPixel = (x, y, a) => {
      sample[(y * 480 + x) * 4 + 3] = a;
    };

    const createdWindows = [];
    class MockWin {
      constructor(opts) {
        this.opts = opts;
        this.destroyed = false;
        const wc = new EventEmitter();
        wc.id = 77;
        wc.session = { getUserAgent: () => 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36' };
        wc.setBackgroundThrottling = () => {};
        wc.startCapture = () => {};
        wc.stopCapture = () => {};
        wc.setWindowOpenHandler = () => {};
        wc.getUserAgent = () => wc.session.getUserAgent();
        wc.setUserAgent = () => {};
        wc.setAudioMuted = () => {};
        wc.executeJavaScript = async () => ({ before: 'visible', after: 'visible', hasFocus: true });
        wc.insertCSS = async () => {};
        wc.getURL = () => 'https://sociabuzz.com/pro/tribe/alert';
        wc.capturePage = async () => {
          captureCount += 1;
          return {
            isEmpty: () => false,
            getSize: () => ({ width: 1920, height: 1080 }),
            resize: ({ width, height }) => {
              if (width === 480 && height === 270) {
                return { toBitmap: () => sample };
              }
              return {
                toPNG: () => {
                  toPngCount += 1;
                  return Buffer.from(`PNG_${toPngCount}`);
                },
              };
            },
            toPNG: () => {
              toPngCount += 1;
              return Buffer.from(`PNG_${toPngCount}`);
            },
          };
        };
        this.webContents = wc;
        createdWindows.push(this);
      }
      isDestroyed() { return this.destroyed; }
      destroy() { this.destroyed = true; }
      setContentSize() {}
      async loadURL() {}
    }

    let renameMode = 'ok'; // 'ok' | 'fail_once' | 'always_eperm'
    let renameAttempts = 0;
    let writeGate = null;
    const customFs = {
      ...fs,
      promises: {
        writeFile: async (p, buf) => {
          if (writeGate) await writeGate.promise;
          fs.writeFileSync(p, buf);
        },
        rename: async (src, dst) => {
          renameAttempts += 1;
          if (renameMode === 'fail_once') {
            renameMode = 'ok';
            throw Object.assign(new Error('EPERM: operation not permitted, rename'), { code: 'EPERM' });
          }
          if (renameMode === 'always_eperm') {
            throw Object.assign(new Error('EPERM: operation not permitted, rename'), { code: 'EPERM' });
          }
          fs.renameSync(src, dst);
        },
      },
    };

    const state = { browserWindows: new Map(), mediaServerPid: 999, editorSampleMs: 0 };
    const events = [];
    const runtime = createBrowserSourceRuntime({
      BROWSER_DEBUG_LOG_KEEP_BYTES,
      BROWSER_DEBUG_LOG_MAX_BYTES,
      BROWSER_PREVIEW_MIN_INTERVAL_MS: 0,
      BROWSER_SOURCE_PARTITION: 'persist:browser-sources',
      BrowserWindow: MockWin,
      electron: {
        webContents: {
          captureServiceName: () => 'svc',
          setupCaptureService: (_pid, ready) => ready(),
          isCaptureServiceAlive: () => true,
        },
      },
      app: { getName: () => 'TikTok LIVE Studio' },
      appDir,
      buildBrowserVisibilityOverrideScript,
      buildVisualUniAttrFromLayer: () => ({}),
      callMediaSdk: async (m) => (m === 'ls_browser.Create' ? { visualId: 'v1', sourceId: 's1' } : { ok: true }),
      serialize: (fn) => fn(),
      clampBrowserSourceDimensions,
      deleteBrowserFrameFiles,
      fs: customFs,
      isAllowedBrowserNavigationUrl,
      isShuttingDown: () => false,
      isSolidOpaqueWhiteBgra,
      normalizeConsoleMessageArgs,
      path,
      redactInlineUrls,
      redactUrl,
      sanitizeBrowserLayerId,
      sanitizeBrowserUserAgent,
      sendEvent: (name, data) => events.push({ name, data }),
      session: {},
      state,
      truncateDebugLogBuffer,
      userDataDir: tmpRoot,
      validateBrowserSourceUrl,
      webFrameMain: null,
    });

    await runtime.createBrowserVisualLayer(
      { id: 'alert_af', sourceWidth: 1920, sourceHeight: 1080, cameraFps: 60 },
      { url: 'https://sociabuzz.com/pro/tribe/alert', autoFitBounds: true },
      1920,
      1080,
      60
    );
    const win = createdWindows[0];
    win.webContents.emit('did-finish-load');
    const setSampling = require('../app/rpc/scene.js')({ state })['mediasdk.setEditorSampling'];
    const flushAsync = async () => {
      for (let i = 0; i < 6; i++) await Promise.resolve();
    };
    const step = async (ms) => {
      t.mock.timers.tick(ms);
      await flushAsync();
    };

    // 1) With editorSampleMs === 0 and autoFit === true, ZERO captures and ZERO PNG writes occur
    await step(2000);
    assert.equal(captureCount, 0);
    assert.equal(toPngCount, 0);

    // 2) With editorSampleMs === 1000 and autoFit === true, cadence is 1000 ms (not forced to 250 ms)
    await setSampling({ seq: 1, interval: 1000 });
    await step(750);
    assert.equal(captureCount, 0);
    await step(250);
    assert.equal(captureCount, 1);
    assert.equal(toPngCount, 1); // first write for initial transparent frame

    // 3) Unchanged transparent frame does NOT encode/write PNG again even after 5 seconds
    for (let i = 0; i < 5; i++) await step(1000);
    assert.equal(captureCount, 6);
    assert.equal(toPngCount, 1);

    // 4) Bounds change (alert appears) -> writes PNG; transient EPERM rename retries once and succeeds with 0 err logs
    await setSampling({ seq: 2, interval: 250 });
    renameMode = 'fail_once';
    renameAttempts = 0;
    setPixel(100, 50, 255);
    setPixel(300, 150, 255);
    await step(250);
    assert.equal(toPngCount, 2);
    assert.equal(renameAttempts, 1);
    // Advance retry delay (120 ms) -> retry succeeds cleanly
    await step(120);
    assert.equal(renameAttempts, 2);
    const latestPath = path.join(tmpRoot, 'browser_frames', 'browser_alert_af_latest.png');
    assert.equal(fs.readFileSync(latestPath, 'utf8'), 'PNG_2');
    const debugLogPath = path.join(tmpRoot, 'browser_frames', 'browser_alert_af_debug.log');
    state.browserWindows.get('alert_af').flushDebug();
    assert.equal(fs.readFileSync(debugLogPath, 'utf8').includes('preview write err='), false);

    // 5) Unchanged visible overlay does NOT rewrite within 2000 ms, then refreshes at >= 2000 ms
    for (let i = 0; i < 7; i++) await step(250); // total 1750 ms after retry write (below 2000 ms)
    assert.equal(toPngCount, 2);
    await step(250); // crosses 2000 ms -> periodic refresh
    assert.equal(toPngCount, 3);

    // 6) In-flight write blocks overlapping toPNG/write calls
    let releaseGate;
    writeGate = { promise: new Promise((r) => { releaseGate = r; }) };
    setPixel(400, 200, 255); // bounds change triggers write #4
    await step(250);
    assert.equal(toPngCount, 4);
    setPixel(450, 220, 255); // another bounds change while #4 is still in flight
    await step(250);
    assert.equal(toPngCount, 4); // did NOT overlap write
    releaseGate();
    writeGate = null;
    await flushAsync();
    // Next tick picks up dirty bounds change now that in-flight write finished
    await step(250);
    assert.equal(toPngCount, 5);

    // 7) Persistent EPERM rate-limits preview write error logs (no spam across repeated failures)
    renameMode = 'always_eperm';
    for (let i = 0; i < 4; i++) {
      setPixel(10 + i, 10 + i, 255); // force bounds change each time
      await step(250);
      await step(150); // allow single retry to fail
    }
    const errLines = fs
      .readFileSync(debugLogPath, 'utf8')
      .split('\n')
      .filter((l) => l.includes('preview write err='));
    assert.equal(errLines.length, 1);

    // 8) Chatty console-message burst is rate-limited
    for (let i = 0; i < 40; i++) {
      win.webContents.emit('console-message', {}, 1, `noisy ping ${i}`, i, 'https://sociabuzz.com/app.js');
    }
    state.browserWindows.get('alert_af').flushDebug();
    const consoleLines = fs
      .readFileSync(debugLogPath, 'utf8')
      .split('\n')
      .filter((l) => l.includes('console[info] noisy ping'));
    assert.equal(consoleLines.length, createBrowserSourceRuntime.CONSOLE_LOG_MAX_PER_WINDOW);

    state.browserWindows.get('alert_af').logDebug('final sentinel');
    runtime.destroyBrowserSource('alert_af');
    assert.ok(fs.readFileSync(debugLogPath, 'utf8').includes('final sentinel'));
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
});

test('computeEffectiveBrowserCaptureSize and shouldRescaleBrowserCapture scale small uncropped overlays safely', () => {
  const {
    computeEffectiveBrowserCaptureSize,
    shouldRescaleBrowserCapture,
  } = createBrowserSourceRuntime;

  // Small 444x250 PNGtuber avatar from 1920x1080 -> 1.25x supersampled even backing texture
  const avatar = computeEffectiveBrowserCaptureSize({
    sourceWidth: 1920,
    sourceHeight: 1080,
    displayWidth: 444,
    displayHeight: 250,
    cropLeft: 0,
    cropTop: 0,
    cropRight: 0,
    cropBottom: 0,
    autoFitBounds: false,
  });
  assert.deepEqual(avatar, { width: 556, height: 314, zoom: 0.2894, scaled: true });

  // Tiny display size clamps zoom at 0.2 and enforces >=128 minimum
  const tiny = computeEffectiveBrowserCaptureSize({
    sourceWidth: 1920,
    sourceHeight: 1080,
    displayWidth: 100,
    displayHeight: 60,
    autoFitBounds: false,
  });
  assert.deepEqual(tiny, { width: 384, height: 216, zoom: 0.2, scaled: true });

  // Thin HUD bar (980x54) never upscales height above its source height
  const hud = computeEffectiveBrowserCaptureSize({
    sourceWidth: 980,
    sourceHeight: 54,
    displayWidth: 400,
    displayHeight: 22,
    autoFitBounds: false,
  });
  assert.equal(hud.scaled, true);
  assert.equal(hud.height <= 54, true);
  assert.equal(hud.width % 2, 0);
  assert.equal(hud.height % 2, 0);

  // Near full-size (>= 0.85 scale) remains unscaled at 1.0x
  assert.deepEqual(
    computeEffectiveBrowserCaptureSize({
      sourceWidth: 1920,
      sourceHeight: 1080,
      displayWidth: 1700,
      displayHeight: 956,
      autoFitBounds: false,
    }),
    { width: 1920, height: 1080, zoom: 1, scaled: false }
  );

  // autoFitBounds and cropped layers always remain unscaled so crop math stays exact
  assert.deepEqual(
    computeEffectiveBrowserCaptureSize({
      sourceWidth: 1920,
      sourceHeight: 1080,
      displayWidth: 444,
      displayHeight: 250,
      autoFitBounds: true,
    }),
    { width: 1920, height: 1080, zoom: 1, scaled: false }
  );
  assert.deepEqual(
    computeEffectiveBrowserCaptureSize({
      sourceWidth: 1920,
      sourceHeight: 1080,
      displayWidth: 444,
      displayHeight: 250,
      cropLeft: 40,
      autoFitBounds: false,
    }),
    { width: 1920, height: 1080, zoom: 1, scaled: false }
  );
  assert.deepEqual(
    computeEffectiveBrowserCaptureSize({
      sourceWidth: 1920,
      sourceHeight: 1080,
      displayWidth: 0,
      displayHeight: 0,
    }),
    { width: 1920, height: 1080, zoom: 1, scaled: false }
  );

  // Rescale thresholds: ignore minor drags, rescale on >20% growth, dramatic shrink, or unscaling
  assert.equal(
    shouldRescaleBrowserCapture(avatar, { width: 620, height: 348, zoom: 0.3229, scaled: true }),
    false
  );
  assert.equal(
    shouldRescaleBrowserCapture(avatar, { width: 700, height: 394, zoom: 0.3646, scaled: true }),
    true
  );
  assert.equal(
    shouldRescaleBrowserCapture(avatar, { width: 1920, height: 1080, zoom: 1, scaled: false }),
    true
  );
  assert.equal(
    shouldRescaleBrowserCapture({ width: 1920, height: 1080, zoom: 1, scaled: false }, avatar),
    true
  );

  // Verify resolveLayerWithLiveSourceSize + composeLayerTransformWithClientCrop map captureW x captureH
  // cleanly onto the exact layer display rectangle without changing cropped layers.
  const scaledLayer = {
    kind: 'browser',
    x: 20,
    y: 800,
    width: 444,
    height: 250,
    sourceWidth: 1920,
    sourceHeight: 1080,
  };
  const resolved = resolveLayerWithLiveSourceSize(scaledLayer, {
    kind: 'browser',
    backend: 'ls_browser',
    sourceWidth: 1920,
    sourceHeight: 1080,
    captureWidth: 556,
    captureHeight: 312,
  });
  const uniAttr = composeLayerTransformWithClientCrop(resolved, 1920, 1080, 60, 8);
  assert.deepEqual(uniAttr.size, { x: 556, y: 312 });
  assert.equal(Math.round(uniAttr.size.x * uniAttr.transform.scale.x), 444);
  assert.equal(Math.round(uniAttr.size.y * uniAttr.transform.scale.y), 250);
  assert.deepEqual(uniAttr.transform.translate, { x: 20, y: 800 });
  assert.deepEqual(uniAttr.transform.clip, { x: 0, y: 0, z: 0, w: 0 });

  const croppedLayer = { ...scaledLayer, cropLeft: 100 };
  const resolvedCropped = resolveLayerWithLiveSourceSize(croppedLayer, {
    kind: 'browser',
    backend: 'ls_browser',
    sourceWidth: 1920,
    sourceHeight: 1080,
    captureWidth: 556,
    captureHeight: 312,
  });
  assert.equal(resolvedCropped.sourceWidth, 1920);
  assert.equal(resolvedCropped.sourceHeight, 1080);
});

test('browser_source display-scaled capture and idle capture sleep state machine pause only transparent idle pages and wake immediately', async (t) => {
  t.mock.timers.enable({ apis: ['setInterval', 'setTimeout', 'Date'] });
  const {
    shouldPauseIdleBrowserCapture,
    BROWSER_ACTIVITY_IPC_CHANNEL,
  } = createBrowserSourceRuntime;

  // Pure state-machine checks
  assert.equal(
    shouldPauseIdleBrowserCapture({
      native: true,
      isCamera: false,
      readyToPaint: true,
      capturePaused: false,
      lastActivityAt: 1000,
      nowMs: 9000,
      isAudible: false,
      bounds: [0, 0, 0, 0],
    }),
    true
  );
  // Never pause visible overlays (non-zero bounds), audible overlays, cameras, or recent activity
  assert.equal(
    shouldPauseIdleBrowserCapture({
      native: true,
      isCamera: false,
      readyToPaint: true,
      capturePaused: false,
      lastActivityAt: 1000,
      nowMs: 20000,
      isAudible: false,
      bounds: [0.1, 0.1, 0.4, 0.4],
    }),
    false
  );
  assert.equal(
    shouldPauseIdleBrowserCapture({
      native: true,
      isCamera: false,
      readyToPaint: true,
      capturePaused: false,
      lastActivityAt: 1000,
      nowMs: 20000,
      isAudible: true,
      bounds: [0, 0, 0, 0],
    }),
    false
  );
  assert.equal(
    shouldPauseIdleBrowserCapture({
      native: true,
      isCamera: true,
      readyToPaint: true,
      capturePaused: false,
      lastActivityAt: 1000,
      nowMs: 20000,
      isAudible: false,
      bounds: [0, 0, 0, 0],
    }),
    false
  );
  assert.equal(
    shouldPauseIdleBrowserCapture({
      native: true,
      isCamera: false,
      readyToPaint: true,
      capturePaused: false,
      lastActivityAt: 5000,
      nowMs: 12999,
      isAudible: false,
      bounds: [0, 0, 0, 0],
    }),
    false
  );

  // Full runtime test with mock ipcMain & BrowserWindow
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-browser-idle-'));
  try {
    const appDir = path.join(tmpRoot, 'resources', 'app');
    const plugin = path.join(appDir, 'electron/sdk/lib/MediaSDK_V2/plugins/browser_visual_source.dll');
    fs.mkdirSync(path.dirname(plugin), { recursive: true });
    fs.writeFileSync(plugin, 'plugin');
    fs.writeFileSync(path.join(tmpRoot, 'capture_service_client.dll'), 'client');

    const ipcMain = new EventEmitter();
    const createdWindows = [];
    const sampleAlphaById = new Map();
    const audibleById = new Map();

    class MockWin {
      constructor(opts) {
        this.opts = opts;
        this.destroyed = false;
        this.zoomHistory = [];
        this.startCalls = [];
        this.stopCalls = 0;
        this.contentSize = [opts.width, opts.height];
        const wc = new EventEmitter();
        wc.id = createdWindows.length + 1;
        wc.session = { getUserAgent: () => 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36' };
        wc.setBackgroundThrottling = () => {};
        wc.setZoomFactor = (z) => {
          this.zoom = z;
          this.zoomHistory.push(z);
        };
        wc.startCapture = (o) => {
          this.capture = { ...o };
          this.startCalls.push({ ...o });
        };
        wc.stopCapture = () => {
          this.capture = null;
          this.stopCalls += 1;
        };
        wc.isCurrentlyAudible = () => Boolean(audibleById.get(wc.id));
        wc.setWindowOpenHandler = () => {};
        wc.getUserAgent = () => wc.session.getUserAgent();
        wc.setUserAgent = () => {};
        wc.setAudioMuted = () => {};
        wc.executeJavaScript = async () => ({ before: 'visible', after: 'visible', hasFocus: true });
        wc.insertCSS = async () => {};
        wc.getURL = () => 'https://example.org/overlay';
        wc.capturePage = async () => {
          const buf = Buffer.alloc(64 * 36 * 4, 0);
          if (sampleAlphaById.get(wc.id)) {
            buf[(10 * 64 + 10) * 4 + 3] = 255;
            buf[(20 * 64 + 30) * 4 + 3] = 255;
          }
          return {
            isEmpty: () => false,
            getSize: () => ({ width: 64, height: 36 }),
            resize: () => ({ toBitmap: () => buf }),
            toBitmap: () => buf,
          };
        };
        this.webContents = wc;
        createdWindows.push(this);
      }
      isDestroyed() { return this.destroyed; }
      destroy() { this.destroyed = true; }
      setContentSize(w, h) { this.contentSize = [w, h]; }
      async loadURL() {}
    }

    const state = { browserWindows: new Map(), mediaServerPid: 555, editorSampleMs: 0 };
    const builtAttrs = [];
    const runtime = createBrowserSourceRuntime({
      BROWSER_DEBUG_LOG_KEEP_BYTES,
      BROWSER_DEBUG_LOG_MAX_BYTES,
      BROWSER_PREVIEW_MIN_INTERVAL_MS: 0,
      BROWSER_SOURCE_PARTITION: 'persist:browser-sources',
      BrowserWindow: MockWin,
      electron: {
        ipcMain,
        webContents: {
          captureServiceName: () => 'svc',
          setupCaptureService: (_pid, ready) => ready(),
          isCaptureServiceAlive: () => true,
        },
      },
      app: { getName: () => 'TikTok LIVE Studio' },
      appDir,
      buildBrowserVisibilityOverrideScript,
      buildVisualUniAttrFromLayer: (layer, cw, ch, fps, vt) => {
        const attr = composeLayerTransformWithClientCrop(layer, cw, ch, fps, vt);
        builtAttrs.push(attr);
        return attr;
      },
      callMediaSdk: async (m) => (m === 'ls_browser.Create' ? { visualId: `v_${createdWindows.length}`, sourceId: 's1' } : { ok: true }),
      serialize: (fn) => fn(),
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
      sendEvent: () => {},
      session: {},
      state,
      truncateDebugLogBuffer,
      userDataDir: tmpRoot,
      validateBrowserSourceUrl,
      webFrameMain: null,
    });

    const flushAsync = async () => {
      for (let i = 0; i < 6; i++) await Promise.resolve();
    };
    const advance = async (ms) => {
      t.mock.timers.tick(ms);
      await flushAsync();
    };

    // Source A: visible 444x250 avatar -> display-scaled to 556x312 @ zoom 0.2894, NEVER paused
    const avatarCreated = await runtime.createBrowserVisualLayer(
      { id: 'avatar_scaled', sourceWidth: 1920, sourceHeight: 1080, width: 444, height: 250, x: 20, y: 800, cameraFps: 60 },
      { url: 'https://reactive.fugi.tech/avatar', autoFitBounds: false },
      1920,
      1080,
      60
    );
    const avatarWin = createdWindows[0];
    sampleAlphaById.set(avatarWin.webContents.id, true);
    assert.equal(avatarCreated.sourceWidth, 1920);
    assert.equal(avatarCreated.sourceHeight, 1080);
    assert.equal(avatarCreated.captureWidth, 556);
    assert.equal(avatarCreated.captureHeight, 314);
    assert.deepEqual(avatarWin.contentSize, [556, 314]);
    assert.equal(avatarWin.zoom, 0.2894);
    assert.deepEqual([avatarWin.capture.width, avatarWin.capture.height], [556, 314]);
    assert.deepEqual(builtAttrs[0].size, { x: 556, y: 314 });

    // Navigation events must re-apply zoom
    avatarWin.webContents.emit('dom-ready');
    avatarWin.webContents.emit('did-finish-load');
    avatarWin.webContents.emit('did-navigate');
    await flushAsync();
    assert.equal(avatarWin.zoomHistory.length >= 4, true);
    assert.equal(avatarWin.zoomHistory.every((z) => z === 0.2894), true);

    // Dynamic rescale (>20% larger): 444x250 -> 1200x675 updates capture size & zoom cleanly
    const avatarRec = state.browserWindows.get('avatar_scaled');
    const rescaled = avatarRec.syncDisplayScale({
      width: 1200,
      height: 675,
      sourceWidth: 1920,
      sourceHeight: 1080,
      payload: { autoFitBounds: false },
    });
    assert.deepEqual([rescaled.width, rescaled.height], [1500, 844]);
    assert.deepEqual(avatarWin.contentSize, [1500, 844]);
    assert.deepEqual([avatarWin.capture.width, avatarWin.capture.height], [1500, 844]);
    assert.equal(avatarWin.stopCalls, 1);
    assert.equal(avatarWin.startCalls.length, 2);

    // Source B: transparent alert overlay (autoFitBounds: true -> unscaled 1920x1080, pauses when idle+silent)
    await runtime.createBrowserVisualLayer(
      { id: 'sobuz_idle', sourceWidth: 1920, sourceHeight: 1080, width: 1518, height: 854, cameraFps: 60 },
      { url: 'https://sociabuzz.com/alert', autoFitBounds: true },
      1920,
      1080,
      60
    );
    const sobuzWin = createdWindows[1];
    sampleAlphaById.set(sobuzWin.webContents.id, false);
    sobuzWin.webContents.emit('did-finish-load');
    await flushAsync();
    assert.deepEqual(sobuzWin.contentSize, [1920, 1080]);
    assert.equal(sobuzWin.zoom, 1);

    // While audible, even a 100% transparent page must NOT pause after 12s
    audibleById.set(sobuzWin.webContents.id, true);
    await advance(12000);
    assert.equal(state.browserWindows.get('sobuz_idle').capturePaused, false);
    assert.equal(sobuzWin.stopCalls, 0);

    // Once silent, after 8s idle -> sobuz pauses, while visible avatar stays running!
    audibleById.set(sobuzWin.webContents.id, false);
    await advance(8000);
    assert.equal(state.browserWindows.get('sobuz_idle').capturePaused, true);
    assert.equal(sobuzWin.stopCalls, 1);
    assert.equal(sobuzWin.capture, null);
    assert.equal(state.browserWindows.get('avatar_scaled').capturePaused, false);
    assert.notEqual(avatarWin.capture, null);

    // Instant wake on preload IPC activity
    ipcMain.emit(BROWSER_ACTIVITY_IPC_CHANNEL, { sender: sobuzWin.webContents });
    assert.equal(state.browserWindows.get('sobuz_idle').capturePaused, false);
    assert.equal(sobuzWin.startCalls.length, 2);
    assert.deepEqual([sobuzWin.capture.width, sobuzWin.capture.height], [1920, 1080]);

    // Pause again after 8s idle, then verify instant wake on media-started-playing
    await advance(8000);
    assert.equal(state.browserWindows.get('sobuz_idle').capturePaused, true);
    sobuzWin.webContents.emit('media-started-playing');
    assert.equal(state.browserWindows.get('sobuz_idle').capturePaused, false);
    assert.equal(sobuzWin.startCalls.length, 3);

    // A transient capture failure must not lose a one-shot alert.
    await advance(8000);
    const resume = sobuzWin.webContents.startCapture;
    let attempts = 0;
    sobuzWin.webContents.startCapture = (opts) => {
      if (++attempts === 1) throw new Error('capture service busy');
      resume(opts);
    };
    sobuzWin.webContents.emit('media-started-playing');
    assert.equal(state.browserWindows.get('sobuz_idle').capturePaused, true);
    await advance(250);
    assert.equal(attempts, 2);
    assert.equal(state.browserWindows.get('sobuz_idle').capturePaused, false);
    assert.equal(sobuzWin.startCalls.length, 4);

    // One auto-fit overlay must not force unrelated hit tests in the background.
    const setSampling = require('../app/rpc/scene.js')({ state })['mediasdk.setEditorSampling'];
    const avatar = state.browserWindows.get('avatar_scaled');
    const alert = state.browserWindows.get('sobuz_idle');
    await setSampling({ seq: 2, interval: 1000, autoFitOnly: true });
    await setSampling({ seq: 1, interval: 250, autoFitOnly: false });
    assert.equal(avatar.captureTimer, null);
    assert.ok(alert.captureTimer);
    assert.ok(avatarWin.capture);
    avatar.setAutoFit(true);
    assert.ok(avatar.captureTimer);
    avatar.setAutoFit(false);
    assert.equal(avatar.captureTimer, null);
    await setSampling({ seq: 3, interval: 250 });
    assert.ok(avatar.captureTimer);

    // With both timers due, take a single native snapshot and alpha scan.
    let reads = 0;
    let scans = 0;
    const capturePage = sobuzWin.webContents.capturePage;
    sobuzWin.webContents.capturePage = async () => {
      reads++;
      const image = await capturePage();
      const bitmap = image.toBitmap;
      image.toBitmap = () => { scans++; return bitmap(); };
      return image;
    };
    await advance(8000);
    assert.equal(reads, 1);
    assert.equal(scans, 1);
    assert.equal(alert.capturePaused, true);
    // Simulate repeated one-shot alerts. Every wake must resume exactly once.
    await setSampling({ seq: 4, interval: 0 });
    const starts = sobuzWin.startCalls.length;
    for (let i = 0; i < 100; i++) {
      ipcMain.emit(BROWSER_ACTIVITY_IPC_CHANNEL, { sender: sobuzWin.webContents });
      assert.ok(sobuzWin.capture);
      assert.equal(sobuzWin.startCalls.length, starts + i + 1);
      await advance(8000);
      assert.equal(alert.capturePaused, true);
    }

    // Destroying all browser sources cleans up the shared ipcMain listener
    runtime.destroyBrowserSource('avatar_scaled');
    // Teardown during a wake retry must not restart a stale visual.
    sobuzWin.webContents.startCapture = () => { attempts++; throw new Error('busy'); };
    sobuzWin.webContents.emit('media-started-playing');
    assert.ok(alert.wakeRetryTimer);
    const beforeDestroy = attempts;
    runtime.destroyBrowserSource('sobuz_idle');
    await advance(500);
    assert.equal(attempts, beforeDestroy);
    assert.equal(alert.wakeRetryTimer, null);
    assert.equal(ipcMain.listenerCount(BROWSER_ACTIVITY_IPC_CHANNEL), 0);

    // Reuse a layer ID like a scene switch and check native handles and timers.
    for (let i = 0; i < 50; i++) {
      await runtime.createBrowserVisualLayer(
        { id: 'reused', sourceWidth: 640, sourceHeight: 360, width: 640, height: 360 },
        { url: 'https://example.org/overlay', autoFitBounds: false },
        640, 360, 30
      );
      const current = state.browserWindows.get('reused');
      current.win.webContents.emit('did-finish-load');
      await flushAsync();
      assert.ok(current.win.capture);
      runtime.destroyBrowserSource('reused');
      assert.equal(current.win.capture, null);
      assert.equal(current.win.isDestroyed(), true);
      assert.equal(current.idleTimer, null);
      assert.equal(state.browserWindows.size, 0);
    }
    assert.equal(ipcMain.listenerCount(BROWSER_ACTIVITY_IPC_CHANNEL), 0);
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
});
