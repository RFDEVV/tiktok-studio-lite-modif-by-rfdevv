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

test('normalizeBoostCardListResponse handles empty, multiple cards, tier names, missing optional fields, and errors', () => {
  assert.equal(buildBoostCardListQuery(), 'ver=2');

  const empty = normalizeBoostCardListResponse({
    status_code: 0,
    data: { cards: [], flags: [] },
    extra: { now: 1734000000000 },
  });
  assert.deepEqual(empty, {
    ok: true,
    statusCode: 0,
    message: '',
    cards: [],
    total: 0,
  });

  const multi = normalizeBoostCardListResponse({
    status_code: 0,
    data: {
      cards: [
        {
          id: '7410001',
          tier: 3,
          goal_tier: 3,
          task_id: 'task_abc',
          task_source: 2,
          expire_time: 1760000000,
          effective_duration: 1800,
          list_shown: false,
        },
        {
          // Duplicate id must be skipped
          id: '7410001',
          goal_tier: 3,
          expire_time: 1760000000,
        },
        {
          // Invalid zero id must be skipped
          id: '0',
          goal_tier: 2,
        },
        {
          // Missing optional fields + upgraded tier 1 (goal_tier 4 -> Tier 1) + ms expire_time
          id: 7410002,
          goal_tier: 4,
          expire_time: 1760086400000,
        },
        {
          // Explicit name, status, and card_source
          id_str: '7410003',
          name: 'Creator Boost',
          status: 1,
          task_id: 'task_xyz',
          card_source: 'campaign',
          expire_time: 1760172800,
          effective_duration: 900,
        },
        {
          // Tier 5 (goal_tier 6 -> display level 5 per modal.00e4f184.js M map)
          id: '7410004',
          goal_tier: 6,
          task_source: 1,
          effective_duration: 3600,
        },
      ],
    },
  });
  assert.equal(multi.ok, true);
  assert.equal(multi.statusCode, 0);
  assert.equal(multi.message, '');
  assert.equal(multi.total, 4);
  assert.deepEqual(multi.cards, [
    {
      id: '7410001',
      taskId: 'task_abc',
      name: 'Tier 3 Boost Card',
      status: 0,
      expireTime: 1760000000,
      effectiveDurationSec: 1800,
      cardSource: '2',
    },
    {
      id: '7410002',
      taskId: '',
      name: 'Tier 1 Boost Card',
      status: 0,
      expireTime: 1760086400,
      effectiveDurationSec: 0,
      cardSource: '',
    },
    {
      id: '7410003',
      taskId: 'task_xyz',
      name: 'Creator Boost',
      status: 1,
      expireTime: 1760172800,
      effectiveDurationSec: 900,
      cardSource: 'campaign',
    },
    {
      id: '7410004',
      taskId: '',
      name: 'Tier 5 Boost Card',
      status: 0,
      expireTime: 0,
      effectiveDurationSec: 3600,
      cardSource: '1',
    },
  ]);

  const errResp = normalizeBoostCardListResponse({
    status_code: 20003,
    data: { prompts: 'Session expired' },
  });
  assert.deepEqual(errResp, {
    ok: false,
    statusCode: 20003,
    message: 'Session expired',
    cards: [],
    total: 0,
  });

  const malformed = normalizeBoostCardListResponse(null);
  assert.equal(malformed.ok, false);
  assert.equal(malformed.statusCode, -1);
  assert.deepEqual(malformed.cards, []);
  assert.equal(malformed.total, 0);
});

test('buildConsumeBoostCardPayload, ack payload, and consume response normalizer match 1.41.2 contract', () => {
  const missingRoom = buildConsumeBoostCardPayload({ cardId: '7410001' });
  assert.equal(missingRoom.ok, false);
  assert.equal(missingRoom.body, '');

  const zeroCard = buildConsumeBoostCardPayload({ roomId: '7717347040850955015', cardId: '0' });
  assert.equal(zeroCard.ok, false);

  const built = buildConsumeBoostCardPayload({
    roomId: '7717347040850955015',
    cardId: '7410001',
    taskId: 'task_abc',
  });
  assert.equal(built.ok, true);
  assert.equal(built.roomId, '7717347040850955015');
  assert.equal(built.cardId, '7410001');
  assert.equal(built.taskId, 'task_abc');
  const parsedBody = new URLSearchParams(built.body);
  assert.equal(parsedBody.get('card_id'), '7410001');
  assert.equal(parsedBody.get('room_id'), '7717347040850955015');
  assert.deepEqual(Array.from(parsedBody.keys()).sort(), ['card_id', 'room_id']);

  const okConsume = normalizeConsumeBoostCardResponse(
    { status_code: 0, data: { boost_end_time: 1760001800 } },
    'task_abc'
  );
  assert.deepEqual(okConsume, {
    ok: true,
    statusCode: 0,
    message: '',
    taskId: 'task_abc',
    endTime: 1760001800,
  });

  const alreadyUsed = normalizeConsumeBoostCardResponse({ status_code: 4003079, data: {} }, 'task_abc');
  assert.equal(alreadyUsed.ok, false);
  assert.equal(alreadyUsed.statusCode, 4003079);
  assert.match(alreadyUsed.message, /one boost card per LIVE/i);
  assert.equal(alreadyUsed.endTime, 0);

  const ackDefault = buildAckBoostCardPayload({ roomId: '7717347040850955015' });
  assert.equal(ackDefault.ok, true);
  assert.equal(ackDefault.ackType, 2);
  assert.equal(ackDefault.body, 'room_id=7717347040850955015&ack_type=2');

  const ackNewTip = buildAckBoostCardPayload({ roomId: '7717347040850955015', ackType: 1 });
  assert.equal(ackNewTip.ok, true);
  assert.equal(ackNewTip.body, 'room_id=7717347040850955015&ack_type=1');

  assert.equal(buildAckBoostCardPayload({ roomId: '' }).ok, false);
  assert.deepEqual(normalizeAckBoostCardResponse({ status_code: 0 }), { ok: true, statusCode: 0 });
  assert.deepEqual(normalizeAckBoostCardResponse({ status_code: 500 }), { ok: false, statusCode: 500 });
});

test('buildBoostedUsersQuery and normalizeBoostedUsersResponse parse total_users and clamp invalid values', () => {
  assert.equal(buildBoostedUsersQuery({}).ok, false);
  assert.equal(buildBoostedUsersQuery({ roomId: '0' }).ok, false);

  const queryBuilt = buildBoostedUsersQuery({ roomId: '7717347040850955015', taskId: 'task_abc' });
  assert.equal(queryBuilt.ok, true);
  assert.equal(queryBuilt.query, 'room_id=7717347040850955015&need_points=true');

  assert.deepEqual(
    normalizeBoostedUsersResponse({
      status_code: 0,
      data: { total_users: 147, points: [{ timestamp: 1760000000, users: 12 }] },
    }),
    { ok: true, statusCode: 0, boostedUsers: 147 }
  );

  assert.deepEqual(
    normalizeBoostedUsersResponse({
      status_code: 0,
      data: { total_users: -5 },
    }),
    { ok: true, statusCode: 0, boostedUsers: 0 }
  );

  assert.deepEqual(
    normalizeBoostedUsersResponse({
      status_code: 0,
      data: {},
    }),
    { ok: true, statusCode: 0, boostedUsers: 0 }
  );

  assert.deepEqual(
    normalizeBoostedUsersResponse({
      status_code: 40001,
      data: { total_users: 99 },
    }),
    { ok: false, statusCode: 40001, boostedUsers: 0 }
  );
});
