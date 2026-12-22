'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {
  parseHashtagListResponse,
  parseGameTagsResponse,
  buildCreateRoomTopicParams,
  sanitizeCreateRoomTitle,
  resolveCreateRoomCoverUri,
  resolveRetryCreateRoomTopics,
  buildCreateRoomFormParams,
  clampAlertCardDimensions,
  validateAlertCardOutPath,
  isAllowedAlertCardNavigationUrl,
  sanitizeAlertCustomCss,
  buildAlertCardHtmlDocument,
  createAlertCardRenderer,
  dispatchRpcLine,
} = require('../app/protocol_core.js');
const createStreamRpcHandlers = require('../app/rpc/stream.js');
const createSceneRpcHandlers = require('../app/rpc/scene.js');

test('parseHashtagListResponse extracts non-gaming topics, gaming second_topic tags, and keeps parseGameTagsResponse backward-compatible', () => {
  const rawHashtagResp = {
    status_code: 0,
    data: {
      live_studio_hashtag: [
        { id: 0, title: 'Invalid Zero' },
        {
          id: 5,
          title: 'Gaming',
          second_topic: [
            { id: 105, show_name: 'Minecraft' },
            { id: 110, full_name: 'Roblox' },
            { id: 'bad_id', show_name: 'Corrupt Tag' },
            { id: 9991, show_name: 'Other Game' },
          ],
        },
        { id: 6, title: 'Entertainment' },
        { id: 6, title: 'Entertainment Duplicate' },
        { first_topic: { id: '12', show_name: 'Chat & Interview' } },
        { id: 'nan_topic', title: 'Invalid' },
      ],
      game_tag_list: [],
    },
  };

  const catalog = parseHashtagListResponse(rawHashtagResp);
  assert.deepEqual(catalog, {
    tags: [
      { id: '105', name: 'Minecraft' },
      { id: '110', name: 'Roblox' },
      { id: '9991', name: 'Other Game' },
    ],
    nonGameTopics: [
      { id: '6', name: 'Entertainment' },
      { id: '12', name: 'Chat & Interview' },
    ],
    defaultNonGameHashtagId: '6',
    otherGameTagId: '9991',
  });

  // Backward-compatible return shape for existing callers
  assert.deepEqual(parseGameTagsResponse(rawHashtagResp), {
    tags: [
      { id: '105', name: 'Minecraft' },
      { id: '110', name: 'Roblox' },
      { id: '9991', name: 'Other Game' },
    ],
  });
});

test('buildCreateRoomTopicParams strictly sanitizes integer IDs and resolves non-gaming and gaming fallbacks', () => {
  const catalog = {
    tags: [{ id: '105', name: 'Minecraft' }],
    nonGameTopics: [
      { id: '6', name: 'Entertainment' },
      { id: '12', name: 'Chat & Interview' },
    ],
    defaultNonGameHashtagId: '6',
    otherGameTagId: '9991',
  };

  // Non-gaming: explicit valid non-5 hashtag wins, gameTagId forced to '0'
  assert.deepEqual(
    buildCreateRoomTopicParams(
      { isGameTopic: false, hashtagId: '12', gameTagId: '105' },
      { hashtag: { id: 6 }, game_tag: { id: 105 } },
      catalog
    ),
    { hashtagId: '12', gameTagId: '0' }
  );

  // Non-gaming: createInfo non-gaming hashtag (e.g. Entertainment 6) preserved instead of forcing '0'
  assert.deepEqual(
    buildCreateRoomTopicParams(
      { isGameTopic: false, hashtagId: null, gameTagId: '105' },
      { hashtag: { id: 6 }, game_tag: { id: 0 } },
      null
    ),
    { hashtagId: '6', gameTagId: '0' }
  );

  // Non-gaming: when createInfo had Gaming (5), falls back to hashtagCatalog.defaultNonGameHashtagId
  assert.deepEqual(
    buildCreateRoomTopicParams(
      { isGameTopic: false, hashtagId: 'not-a-number' },
      { hashtag: { id: 5 }, game_tag: { id: 105 } },
      catalog
    ),
    { hashtagId: '6', gameTagId: '0' }
  );

  // Non-gaming: without createInfo non-game topic or catalog, falls back to '0'
  assert.deepEqual(
    buildCreateRoomTopicParams({ isGameTopic: false, hashtagId: '5' }, { hashtag: { id: 5 } }, null),
    { hashtagId: '0', gameTagId: '0' }
  );

  // Gaming: rejects garbage non-numeric gameTagId and falls back to createInfo.game_tag.id
  assert.deepEqual(
    buildCreateRoomTopicParams(
      { isGameTopic: true, hashtagId: 'bad', gameTagId: 'minecraft-tag' },
      { game_tag: { id: 105 } },
      catalog
    ),
    { hashtagId: '5', gameTagId: '105' }
  );

  // Gaming: falls back to catalog.otherGameTagId when no explicit or createInfo game tag exists
  assert.deepEqual(
    buildCreateRoomTopicParams(
      { isGameTopic: true, gameTagId: '0' },
      { game_tag: { id: 0 } },
      catalog
    ),
    { hashtagId: '5', gameTagId: '9991' }
  );

  // Gaming: falls back to '-1' when catalog is absent
  assert.deepEqual(
    buildCreateRoomTopicParams({ isGameTopic: true, gameTagId: 'NaN' }, {}, null),
    { hashtagId: '5', gameTagId: '-1' }
  );
});

test('sanitizeCreateRoomTitle and buildCreateRoomFormParams enforce 32-codepoint limit, strip control chars, and handle cover_uri', () => {
  // Strips newlines, tabs, ASCII control chars, collapses whitespace
  assert.equal(
    sanitizeCreateRoomTitle('  Mabar\r\nMLBB\t\x07Rank   Mythic  ', 'Fallback'),
    'Mabar MLBB Rank Mythic'
  );

  // Truncates cleanly to 32 Unicode code points without splitting surrogate pairs (emojis)
  const emojiTitle = '🔥🎮🚀'.repeat(15); // 45 code points (90 UTF-16 code units)
  const sanitizedEmoji = sanitizeCreateRoomTitle(emojiTitle, '');
  assert.equal(Array.from(sanitizedEmoji).length, 32);
  assert.equal(sanitizedEmoji, '🔥🎮🚀'.repeat(10) + '🔥🎮');
  // Verify no lone surrogates exist
  assert.equal(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/.test(sanitizedEmoji), false);

  const longAscii = 'Push Rank Sampai Pagi Bareng Viewers TikTok Live';
  const sanitizedAscii = sanitizeCreateRoomTitle(longAscii);
  assert.equal(Array.from(sanitizedAscii).length <= 32, true);
  assert.equal(sanitizedAscii, 'Push Rank Sampai Pagi Bareng Vie');

  // Falls back to createInfoTitle, then 'Live Streaming'
  assert.equal(sanitizeCreateRoomTitle(' \r\n\t\x00 ', '  Chill Stream  '), 'Chill Stream');
  assert.equal(sanitizeCreateRoomTitle('', '   '), 'Live Streaming');

  // Cover URI resolution priority & empty cover_uri omission
  assert.equal(
    resolveCreateRoomCoverUri(
      {},
      { cover: { uri: '' } },
      { status_code: 0, data: { user: { avatar_large: { uri: 'tos-alisg-avt-0068/anchor_avt' } } } }
    ),
    'tos-alisg-avt-0068/anchor_avt'
  );
  assert.equal(
    resolveCreateRoomCoverUri({}, { cover_uri: 'tos-maliva-i-0000/saved_cover' }, null),
    'tos-maliva-i-0000/saved_cover'
  );

  const noCoverForm = buildCreateRoomFormParams({
    params: { title: 'Test Stream', isGameTopic: true, gameTagId: '105' },
    createInfo: { cover: { uri: '' } },
  });
  assert.equal(noCoverForm.coverUri, '');
  assert.equal(noCoverForm.form.has('cover_uri'), false);
  assert.equal(noCoverForm.form.get('screenshot_cover_status'), '1');
  assert.equal(noCoverForm.form.get('hashtag_id'), '5');
  assert.equal(noCoverForm.form.get('game_tag_id'), '105');

  const withCoverForm = buildCreateRoomFormParams({
    params: { title: 'Test Stream', isGameTopic: true, gameTagId: '105' },
    createInfo: { cover: { uri: 'tos-alisg/room_cover_123' } },
  });
  assert.equal(withCoverForm.form.get('cover_uri'), 'tos-alisg/room_cover_123');
});

test('webcast.createRoom self-heals 10011 Request params error once using hashtag/list and live_info fallbacks', async () => {
  // Case 1: Non-gaming room sent hashtag_id=0 and empty cover_uri -> 10011 -> self-heals with hashtag/list + live_info
  const calls1 = [];
  const state1 = { mediaSdkReady: true, webcastBaseUrl: 'https://webcast.tiktokv.com' };
  const handlers1 = createStreamRpcHandlers({
    state: state1,
    buildCreateRoomTopicParams,
    parseGameTagsResponse,
    liveIm: { stop() {} },
    syncSessionCookiesAcrossDomains: async () => {},
    async ttFetchJson(url, options) {
      calls1.push({ url, body: options && options.body });
      if (url.endsWith('/webcast/room/create_info/')) {
        return {
          status_code: 0,
          data: {
            title: 'Old Title',
            hashtag: { id: 5 },
            game_tag: { id: 105 },
            cover: { uri: '' },
          },
        };
      }
      if (url.endsWith('/webcast/room/hashtag/list/')) {
        return {
          status_code: 0,
          data: {
            live_studio_hashtag: [
              { id: 5, title: 'Gaming', second_topic: [{ id: 105, show_name: 'Minecraft' }] },
              { id: 6, title: 'Entertainment' },
            ],
          },
        };
      }
      if (url.endsWith('/webcast/anchor/live_info/get/')) {
        return {
          status_code: 0,
          data: {
            cover: { uri: 'tos-alisg/live_info_cover_99' },
            user: { avatar_large: { uri: 'tos-alisg/avatar_99' } },
          },
        };
      }
      if (url.endsWith('/webcast/room/create/')) {
        const form = new URLSearchParams(options.body);
        if (form.get('hashtag_id') === '0') {
          return { status_code: 10011, data: { prompts: 'Request params error' } };
        }
        assert.equal(form.get('hashtag_id'), '6');
        assert.equal(form.get('game_tag_id'), '0');
        assert.equal(form.get('cover_uri'), 'tos-alisg/live_info_cover_99');
        assert.equal(Array.from(form.get('title')).length, 32);
        return { status_code: 0, data: { id_str: '77112233445566' } };
      }
      throw new Error(`Unexpected URL: ${url}`);
    },
  });

  const roomResp1 = await handlers1['webcast.createRoom']({
    title: 'Ngobrol Santai Malam Minggu Bareng Semua Penonton Setia\nDi TikTok!',
    isGameTopic: false,
  });
  assert.equal(roomResp1.status_code, 0);
  assert.equal(roomResp1.data.id_str, '77112233445566');
  assert.equal(calls1.filter((c) => c.url.endsWith('/webcast/room/create/')).length, 2);

  // Case 2: Gaming room with retired/stale saved gameTagId ('888999') -> 10011 -> self-heals to createInfo's valid tag ('105')
  const createBodies2 = [];
  const state2 = { mediaSdkReady: true, webcastBaseUrl: 'https://webcast.tiktokv.com' };
  const handlers2 = createStreamRpcHandlers({
    state: state2,
    buildCreateRoomTopicParams,
    parseGameTagsResponse,
    liveIm: { stop() {} },
    syncSessionCookiesAcrossDomains: async () => {},
    async ttFetchJson(url, options) {
      if (url.endsWith('/webcast/room/create_info/')) {
        return {
          status_code: 0,
          data: {
            hashtag: { id: 5 },
            game_tag: { id: 105 },
            cover: { uri: '' },
          },
        };
      }
      if (url.endsWith('/webcast/room/hashtag/list/')) {
        return {
          status_code: 0,
          data: {
            game_tag_list: [
              { id: 105, show_name: 'Minecraft' },
              { id: 110, show_name: 'Roblox' },
            ],
          },
        };
      }
      if (url.endsWith('/webcast/anchor/live_info/get/')) {
        return { status_code: 0, data: {} };
      }
      if (url.endsWith('/webcast/room/create/')) {
        createBodies2.push(options.body);
        const form = new URLSearchParams(options.body);
        if (form.get('game_tag_id') === '888999') {
          return { status_code: 10011, data: { prompts: 'Request params error' } };
        }
        assert.equal(form.get('hashtag_id'), '5');
        assert.equal(form.get('game_tag_id'), '105');
        assert.equal(form.has('cover_uri'), false);
        return { status_code: 0, data: { id_str: '77998877665544' } };
      }
      throw new Error(`Unexpected URL: ${url}`);
    },
  });

  const roomResp2 = await handlers2['webcast.createRoom']({
    title: 'Minecraft Survival',
    isGameTopic: true,
    gameTagId: '888999',
  });
  assert.equal(roomResp2.status_code, 0);
  assert.equal(roomResp2.data.id_str, '77998877665544');
  assert.equal(createBodies2.length, 2);

  // Case 3: Persistent 10011 retries at most once (2 create requests total) and returns the 10011 response
  let createCalls3 = 0;
  const state3 = { mediaSdkReady: true, webcastBaseUrl: 'https://webcast.tiktokv.com' };
  const handlers3 = createStreamRpcHandlers({
    state: state3,
    buildCreateRoomTopicParams,
    parseGameTagsResponse,
    liveIm: { stop() {} },
    syncSessionCookiesAcrossDomains: async () => {},
    async ttFetchJson(url) {
      if (url.endsWith('/webcast/room/create_info/')) return { status_code: 0, data: {} };
      if (url.endsWith('/webcast/room/hashtag/list/')) return { status_code: 0, data: {} };
      if (url.endsWith('/webcast/anchor/live_info/get/')) return { status_code: 0, data: {} };
      if (url.endsWith('/webcast/room/create/')) {
        createCalls3 += 1;
        return { status_code: 10011, data: { prompts: 'Request params error' } };
      }
      throw new Error(`Unexpected URL: ${url}`);
    },
  });
  const roomResp3 = await handlers3['webcast.createRoom']({ title: 'Test', isGameTopic: true });
  assert.equal(roomResp3.status_code, 10011);
  assert.equal(createCalls3, 2);

  // Case 4: Gaming room with unset gameTagId sends -1 on Attempt 1, and retry picks a positive game tag
  // even when hashtag/list has no "Others" tag (never stuck repeating -1, never regressing positive -> -1).
  const noOthersCatalog = parseHashtagListResponse({
    status_code: 0,
    data: {
      live_studio_hashtag: [
        {
          id: 5,
          title: 'Gaming',
          second_topic: [
            { id: 105, show_name: 'Minecraft' },
            { id: 110, show_name: 'Roblox' },
          ],
        },
      ],
    },
  });
  assert.equal(noOthersCatalog.otherGameTagId, '-1');
  assert.deepEqual(
    resolveRetryCreateRoomTopics(
      { isGameTopic: true, gameTagId: '' },
      {},
      noOthersCatalog,
      { hashtagId: '5', gameTagId: '-1', coverUri: '' },
      ''
    ),
    { hashtagId: '5', gameTagId: '105' }
  );
  // If Attempt 1 had '105' with empty cover and liveInfo supplies a cover on retry, keep user's '105'
  const retryWithLiveInfoCover = buildCreateRoomFormParams({
    params: { title: 'MC Live', isGameTopic: true, gameTagId: '105' },
    createInfo: { cover: { uri: '' } },
    hashtagCatalog: noOthersCatalog,
    liveInfo: { status_code: 0, data: { cover: { uri: 'tos-alisg/live_cover_mc' } } },
    isRetry: true,
    previousAttempt: { hashtagId: '5', gameTagId: '105', coverUri: '' },
  });
  assert.equal(retryWithLiveInfoCover.gameTagId, '105');
  assert.equal(retryWithLiveInfoCover.coverUri, 'tos-alisg/live_cover_mc');
  // If cover did NOT change and '105' failed, try next positive tag '110' (never regress to '-1')
  assert.deepEqual(
    resolveRetryCreateRoomTopics(
      { isGameTopic: true, gameTagId: '105' },
      {},
      noOthersCatalog,
      { hashtagId: '5', gameTagId: '105', coverUri: '' },
      ''
    ),
    { hashtagId: '5', gameTagId: '110' }
  );

  // Case 5: Global host https://webcast.tiktokv.com returns persistent 10011 even after retry,
  // while distinct state.regionalWebcastBaseUrl succeeds -> fails over to regional host & updates activeRoom host.
  const hostCalls5 = [];
  const state5 = {
    mediaSdkReady: true,
    webcastBaseUrl: 'https://webcast.tiktokv.com',
    regionalWebcastBaseUrl: 'https://webcast16-normal-c-alisg.tiktokv.com',
  };
  const handlers5 = createStreamRpcHandlers({
    state: state5,
    buildCreateRoomTopicParams,
    parseGameTagsResponse,
    liveIm: { stop() {} },
    syncSessionCookiesAcrossDomains: async () => {},
    async ttFetchJson(url, options) {
      hostCalls5.push({ url, body: options && options.body });
      if (url === 'https://webcast.tiktokv.com/webcast/room/create_info/') {
        return { status_code: 0, data: { title: 'Global Info', cover: { uri: '' } } };
      }
      if (url === 'https://webcast16-normal-c-alisg.tiktokv.com/webcast/room/create_info/') {
        return {
          status_code: 0,
          data: {
            title: 'Regional Info',
            hashtag: { id: 5 },
            game_tag: { id: 208 },
            cover: { uri: 'tos-alisg/regional_cover' },
          },
        };
      }
      if (url.endsWith('/webcast/room/hashtag/list/')) {
        return {
          status_code: 0,
          data: {
            live_studio_hashtag: [
              {
                id: 5,
                title: 'Gaming',
                second_topic: [
                  { id: 105, show_name: 'Minecraft' },
                  { id: 208, show_name: 'Mobile Legends' },
                ],
              },
            ],
          },
        };
      }
      if (url.endsWith('/webcast/anchor/live_info/get/')) {
        return { status_code: 0, data: {} };
      }
      if (url === 'https://webcast.tiktokv.com/webcast/room/create/') {
        return { status_code: 10011, data: { prompts: 'Request params error' } };
      }
      if (url === 'https://webcast16-normal-c-alisg.tiktokv.com/webcast/room/create/') {
        const form = new URLSearchParams(options.body);
        assert.notEqual(form.get('game_tag_id'), '-1');
        assert.equal(form.get('game_tag_id'), '208');
        assert.equal(form.get('cover_uri'), 'tos-alisg/regional_cover');
        return { status_code: 0, data: { id_str: '77554433221100' } };
      }
      if (url === 'https://webcast16-normal-c-alisg.tiktokv.com/webcast/room/ping/anchor/') {
        return { status_code: 0, data: {} };
      }
      throw new Error(`Unexpected URL: ${url}`);
    },
  });
  const roomResp5 = await handlers5['webcast.createRoom']({ title: 'Push Mythic', isGameTopic: true });
  assert.equal(roomResp5.status_code, 0);
  assert.equal(roomResp5.data.id_str, '77554433221100');
  assert.equal(state5.webcastBaseUrl, 'https://webcast16-normal-c-alisg.tiktokv.com');
  const finishResp5 = await handlers5['webcast.finishRoom']({ roomId: '77554433221100' });
  assert.equal(finishResp5.status_code, 0);
  assert.equal(
    hostCalls5.some((c) => c.url === 'https://webcast16-normal-c-alisg.tiktokv.com/webcast/room/ping/anchor/'),
    true
  );
});

test('buildAlertCardHtmlDocument preserves local CSS (:root, @keyframes, clip-path, ::before), settles animations, and escapes XSS', () => {
  const userCss = `@import url('https://fonts.googleapis.com/css2?family=Plus+Jakarta+Sans:wght@600;700;800&display=swap');
:root {
  --card-bg: rgba(250, 248, 242, 0.96);
  --card-radius: 6px;
  --follow-color: #10B981;
}
@keyframes hudAlertIn {
  0% { opacity: 0; transform: translateX(-18px) scale(0.97); }
  100% { opacity: 1; transform: translateX(0) scale(1); }
}
html, body {
  background: transparent !important;
  font-family: 'Plus Jakarta Sans', sans-serif !important;
  overflow: hidden !important;
}
.card::before {
  content: "★ > >";
  clip-path: polygon(0 0, 100% 0, 85% 100%, 0% 100%);
}
</sty</stylele><script>alert("xss")</script>`;

  const html = buildAlertCardHtmlDocument({
    kind: 'follow',
    username: '<img src=x onerror=alert(1)>Raka',
    bodyText: 'followed the stream & said "hi"',
    badgeText: '<b>NEW FOLLOWER</b>',
    count: 1,
    diamonds: 0,
    lightCard: false,
    customCss: userCss,
    avatarDataUrl: 'javascript:alert(1)',
    bgImageDataUrl: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
    bgOverrideRgba: [250, 248, 242, 245],
  });

  // 1. Semantic unlocked DOM structure & classes
  assert.ok(html.includes('<body class="alert-body follow dark" data-kind="follow"'));
  assert.ok(html.includes('<div class="alert-root follow" data-kind="follow">'));
  assert.ok(html.includes('<div class="alert-card card follow" data-kind="follow" data-username-length="'));
  assert.ok(html.includes('<div class="alert-avatar avatar">'));
  assert.ok(html.includes('<div class="alert-content content">'));
  assert.ok(html.includes('<div class="alert-badge badge">&lt;b&gt;NEW FOLLOWER&lt;/b&gt;</div>'));
  assert.ok(
    html.includes(
      '<div class="alert-title alert-username username">&lt;img src=x onerror=alert(1)&gt;Raka</div>'
    )
  );
  assert.ok(
    html.includes('<div class="alert-message message">followed the stream &amp; said &quot;hi&quot;</div>')
  );

  // 2. Unsafe javascript: avatarDataUrl is rejected and falls back to initial monogram ('I' from '<img...')
  assert.equal(html.includes('javascript:alert(1)'), false);
  assert.ok(html.includes('class="alert-avatar-initial avatar-initial"'));
  // Valid base64 PNG bgImageDataUrl is preserved
  assert.ok(html.includes('data:image/png;base64,iVBORw0KGgo'));

  // 3. Nested </style breakout is completely neutralized while valid local CSS (quotes, >, clip-path, @keyframes) stays intact
  const styleCloseMatches = html.match(/<\/style>/gi) || [];
  assert.equal(styleCloseMatches.length, 3); // Exactly #alert-base-css, #alert-user-css, #alert-anim-settle
  assert.doesNotMatch(html, /@import|fonts\.googleapis/);
  assert.ok(html.includes('--card-bg: rgba(250, 248, 242, 0.96);'));
  assert.ok(html.includes('content: "★ > >";'));
  assert.ok(html.includes('clip-path: polygon(0 0, 100% 0, 85% 100%, 0% 100%);'));

  // 4. Cascade order: #alert-base-css < #alert-user-css < #alert-anim-settle (high-specificity + 0s duration)
  const baseIdx = html.indexOf('<style id="alert-base-css">');
  const userIdx = html.indexOf('<style id="alert-user-css">');
  const settleIdx = html.indexOf('<style id="alert-anim-settle">');
  assert.ok(baseIdx > 0 && userIdx > baseIdx && settleIdx > userIdx);
  assert.ok(html.includes('html body.alert-body .alert-root .alert-card.card'));
  assert.ok(html.includes('html body#alert-body-root.alert-body .alert-root .alert-card.card'));
  assert.ok(html.includes('animation-delay: -60s !important;'));
  assert.ok(html.includes('animation-duration: 0s !important;'));
  assert.ok(html.includes('animation-play-state: paused !important;'));
  assert.ok(html.includes('transition-duration: 0s !important;'));

  // 5. Valid avatarDataUrl renders <img> inside .alert-avatar
  const withAvatarHtml = buildAlertCardHtmlDocument({
    kind: 'gift',
    username: 'Nadia',
    bodyText: 'sent Rose x5',
    count: 5,
    diamonds: 5,
    lightCard: true,
    avatarDataUrl: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR4nGNgAAIAAAUAAXpeqz8AAAAASUVORK5CYII=',
  });
  assert.ok(withAvatarHtml.includes('<body class="alert-body gift light" data-kind="gift"'));
  assert.ok(withAvatarHtml.includes('--accent-color: var(--gift-color);'));
  assert.ok(withAvatarHtml.includes('<img class="alert-avatar-img avatar-img" src="data:image/png;base64,iVBORw0KGgo'));
  assert.ok(withAvatarHtml.includes('<div class="alert-badge badge">GIFT x5</div>'));
});

test('mediasdk.renderAlertCard validates params, serializes concurrent renders on one offscreen BrowserWindow, enforces navigation & permission locks, and auto-destroys after 30s idle', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-alert-card-'));
  t.after(() => fs.rmSync(tmpDir, { recursive: true, force: true }));

  assert.deepEqual(clampAlertCardDimensions(undefined, undefined), { width: 760, height: 148 });
  assert.deepEqual(clampAlertCardDimensions(10, 8), { width: 64, height: 32 });
  assert.deepEqual(clampAlertCardDimensions(4000, 3000), { width: 1920, height: 1080 });
  assert.throws(() => validateAlertCardOutPath(''), /non-empty \.png/);
  assert.throws(() => validateAlertCardOutPath('C:\\temp\\alert.jpg'), /\.png/);
  assert.throws(() => validateAlertCardOutPath('.png'), /\.png/);
  assert.equal(isAllowedAlertCardNavigationUrl('about:blank'), true);
  assert.equal(isAllowedAlertCardNavigationUrl('data:text/html;charset=utf-8,%3Chtml%3E'), true);
  assert.equal(isAllowedAlertCardNavigationUrl('https://evil.example/phish'), false);
  assert.equal(isAllowedAlertCardNavigationUrl('file:///C:/Windows/win.ini'), false);
  assert.equal(isAllowedAlertCardNavigationUrl('javascript:alert(1)'), false);

  const createdWindows = [];
  const activeOrders = [];
  let inFlightLoads = 0;
  let maxConcurrentLoads = 0;
  let permissionDecision = null;
  let permissionCheckResult = null;
  let hangFontsOffline = false;
  let onOfflineHangEntered = null;

  const fakeSession = {
    fromPartition(name) {
      assert.equal(name, 'persist:browser-sources');
      return {
        setPermissionRequestHandler(fn) {
          fn({}, 'media', (allowed) => {
            permissionDecision = allowed;
          });
        },
        setPermissionCheckHandler(fn) {
          permissionCheckResult = fn({}, 'geolocation');
        },
      };
    },
  };

  class MockAlertBrowserWindow extends EventEmitter {
    constructor(opts) {
      super();
      this.opts = opts;
      this.destroyed = false;
      this.sizes = [];
      this.loadedUrls = [];
      const wc = new EventEmitter();
      wc.setBackgroundThrottling = () => {};
      wc.setAudioMuted = (m) => {
        this.muted = m;
      };
      wc.setFrameRate = (fps) => {
        this.fps = fps;
      };
      wc.setWindowOpenHandler = (fn) => {
        this.windowOpenHandler = fn;
      };
      wc.startPainting = () => {
        this.startedPainting = true;
      };
      wc.executeJavaScript = async (script) => {
        assert.ok(script.includes('document.getAnimations({ subtree: true })'));
        assert.ok(script.includes('a.finish()'));
        assert.ok(script.includes('document.fonts'));
        assert.ok(script.includes('requestAnimationFrame'));
        if (hangFontsOffline) {
          if (typeof onOfflineHangEntered === 'function') {
            queueMicrotask(onOfflineHangEntered);
          }
          // Simulate offline font hang exceeding 600ms settleTimeoutMs
          return new Promise(() => {});
        }
        return true;
      };
      wc.capturePage = async () => {
        const [w, h] = this.currentSize || [opts.width, opts.height];
        const tag = `PNG_${w}x${h}_#${this.loadedUrls.length}`;
        return {
          isEmpty: () => false,
          getSize: () => ({ width: w, height: h }),
          toPNG: () => Buffer.from(tag, 'utf8'),
        };
      };
      this.webContents = wc;
      createdWindows.push(this);
    }

    setContentSize(w, h) {
      this.currentSize = [w, h];
      this.sizes.push([w, h]);
    }

    async loadURL(url) {
      inFlightLoads += 1;
      maxConcurrentLoads = Math.max(maxConcurrentLoads, inFlightLoads);
      this.loadedUrls.push(url);
      await Promise.resolve();
      activeOrders.push(this.loadedUrls.length);
      inFlightLoads -= 1;
    }

    isDestroyed() {
      return this.destroyed;
    }

    destroy() {
      this.destroyed = true;
      this.emit('closed');
    }
  }

  const state = { shuttingDown: false };
  const renderer = createAlertCardRenderer({
    BrowserWindow: MockAlertBrowserWindow,
    session: fakeSession,
    fs,
    path,
    partition: 'persist:browser-sources',
    state,
    isShuttingDown: () => state.shuttingDown,
  });

  const sceneHandlers = createSceneRpcHandlers({
    renderAlertCard: renderer.renderAlertCard,
    state,
    fs,
    path,
  });

  // Invalid outPath rejects cleanly via RPC without spawning any BrowserWindow
  const badRpcResp = JSON.parse(
    await dispatchRpcLine(
      JSON.stringify({
        id: 1,
        method: 'mediasdk.renderAlertCard',
        params: { outPath: path.join(tmpDir, 'bad.jpg') },
      }),
      sceneHandlers
    )
  );
  assert.equal(badRpcResp.ok, false);
  assert.match(badRpcResp.error, /\.png/);
  assert.equal(createdWindows.length, 0);

  // Two concurrent renderAlertCard RPCs serialize on the SAME single offscreen BrowserWindow
  const out1 = path.join(tmpDir, 'alert_1.png');
  const out2 = path.join(tmpDir, 'nested', 'alert_2.png');
  const [res1, res2] = await Promise.all([
    sceneHandlers['mediasdk.renderAlertCard']({
      outPath: out1,
      width: 760,
      height: 148,
      kind: 'follow',
      username: 'Alice',
      bodyText: 'followed the stream',
      badgeText: 'NEW FOLLOWER',
      customCss: ':root { --card-bg: rgba(250, 248, 242, 0.96); }',
    }),
    sceneHandlers['mediasdk.renderAlertCard']({
      outPath: out2,
      width: 2400, // clamped to 1920
      height: 20, // clamped to 32
      kind: 'gift',
      username: 'Bob',
      bodyText: 'sent Lion',
      count: 1,
      diamonds: 29999,
      customCss: '.card { border-radius: 16px; }',
    }),
  ]);

  assert.deepEqual(res1, { ok: true, width: 760, height: 148 });
  assert.deepEqual(res2, { ok: true, width: 1920, height: 32 });
  assert.equal(createdWindows.length, 1);
  assert.equal(maxConcurrentLoads, 1);
  assert.equal(permissionDecision, false);
  assert.equal(permissionCheckResult, false);
  assert.equal(fs.readFileSync(out1, 'utf8'), 'PNG_760x148_#1');
  assert.equal(fs.readFileSync(out2, 'utf8'), 'PNG_1920x32_#2');
  assert.equal(fs.existsSync(`${out1}.tmp`), false);
  assert.equal(fs.existsSync(`${out2}.tmp`), false);

  // Verify offscreen BrowserWindow options and navigation restrictions
  const win = createdWindows[0];
  assert.equal(win.opts.show, false);
  assert.equal(win.opts.frame, false);
  assert.equal(win.opts.transparent, true);
  assert.equal(win.opts.backgroundColor, '#00000000');
  assert.equal(win.opts.webPreferences.offscreen, true);
  assert.equal(win.opts.webPreferences.sandbox, true);
  assert.equal(win.opts.webPreferences.contextIsolation, true);
  assert.equal(win.opts.webPreferences.nodeIntegration, false);
  assert.equal(win.opts.webPreferences.partition, 'persist:browser-sources');
  assert.deepEqual(win.windowOpenHandler({ url: 'https://google.com' }), { action: 'deny' });

  let blockedHttps = false;
  win.webContents.emit(
    'will-navigate',
    {
      preventDefault() {
        blockedHttps = true;
      },
    },
    'https://evil.example/redirect'
  );
  assert.equal(blockedHttps, true);

  let blockedData = false;
  win.webContents.emit(
    'will-navigate',
    {
      preventDefault() {
        blockedData = true;
      },
    },
    'data:text/html;charset=utf-8,%3Cbody%3Eok%3C%2Fbody%3E'
  );
  assert.equal(blockedData, false);

  // Offline font hang settles cleanly via the 600ms bound without stalling alert output
  hangFontsOffline = true;
  onOfflineHangEntered = () => {
    t.mock.timers.tick(610);
  };
  const out3 = path.join(tmpDir, 'alert_offline.png');
  const res3 = await sceneHandlers['mediasdk.renderAlertCard']({
    outPath: out3,
    kind: 'share',
    username: 'OfflineUser',
    bodyText: 'shared the LIVE',
  });
  onOfflineHangEntered = null;
  assert.deepEqual(res3, { ok: true, width: 760, height: 148 });
  assert.equal(fs.existsSync(out3), true);
  hangFontsOffline = false;

  // Auto-destroys the offscreen BrowserWindow after 30_000 ms of inactivity (0 MB idle RAM)
  assert.equal(win.isDestroyed(), false);
  t.mock.timers.tick(29999);
  assert.equal(win.isDestroyed(), false);
  t.mock.timers.tick(2);
  assert.equal(win.isDestroyed(), true);
  assert.equal(state.alertCardWin, null);

  // Subsequent alert lazily spawns a new offscreen BrowserWindow, and destroyAlertCardWindow cleans up on shutdown
  const out4 = path.join(tmpDir, 'alert_after_idle.png');
  const res4 = await sceneHandlers['mediasdk.renderAlertCard']({
    outPath: out4,
    kind: 'follow',
    username: 'AfterIdle',
    bodyText: 'followed',
  });
  assert.deepEqual(res4, { ok: true, width: 760, height: 148 });
  assert.equal(createdWindows.length, 2);
  assert.equal(createdWindows[1].isDestroyed(), false);

  renderer.destroyAlertCardWindow();
  assert.equal(createdWindows[1].isDestroyed(), true);
  assert.equal(state.alertCardWin, null);
});

test('alert variables preserve the original metrics, expose hooks and allow local overrides', () => {
  const defaults = {
  "avatar-size": "68px",
  "avatar-radius": "999px",
  "card-padding": "14px 20px",
  "card-gap": "16px",
  "username-size": "22px",
  "message-size": "15px",
  "badge-display": "inline-flex",
  "card-shadow": "0 8px 22px rgba(0, 0, 0, 0.2)",
  "card-direction": "row",
  "text-align": "left",
  "accent-bar-width": "4px"
};
  const css = ':root{--card-direction:row-reverse;--badge-display:none;--avatar-size:42px}';
  const html = buildAlertCardHtmlDocument({username:'🚀Ab',customCss:css});
  const base = html.split('<style id="alert-base-css">')[1].split('</style>')[0];
  for (const [key,val] of Object.entries(defaults)) {
    assert.ok(base.includes('--'+key+': '+val+';'), key);
    assert.ok(base.includes('var(--'+key+')'), key);
  }
  assert.ok(html.includes('data-username-length="3" data-has-avatar="false" data-has-message="false"'));
  assert.ok(html.includes('<style id="alert-user-css">'+css+'</style>'));
  assert.ok(html.includes("default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:"));
});

test('hidden alert documents block imports and external CSS fetches but allow embedded images', () => {
  assert.doesNotMatch(sanitizeAlertCustomCss("</st/**/yle>"), /<\/style/i);
  const image = 'url("data:image/png;base64,AA==")';
  for (const raw of [
    '@import "https://outside.invalid/a;b" screen;',
    '@IMPORT url(//outside.invalid/style.css);',
    '.alert-card{background:uRl( "https://outside.invalid/a.png" )}',
    '.avatar{background:url(//outside.invalid/img)}',
    '.message{background:image-set("https://outside.invalid/img" 1x)}',
    '@font-face{src:url(file:///outside.invalid)}',
    String.raw`.avatar{background:\75rl(https://outside.invalid/a)}`,
    String.raw`@\69mport "https://outside.invalid/a";`,
    '.avatar{background:u/**/rl(http://outside.invalid)}',
  ]) {
    const css = sanitizeAlertCustomCss(raw + '.alert-avatar{background:'+image+'}');
    assert.doesNotMatch(css, /outside\.invalid|@import/i);
    assert.ok(css.includes(image));
  }
});

test('bundled card styles keep their CSS and event hooks in the isolated renderer', () => {
  for (const name of ['comic', 'gold', 'cyber']) {
    const css = fs.readFileSync(path.join(__dirname, '../../crates/studio-app/src/obs_model/presets', name + '.css'), 'utf8');
    const html = buildAlertCardHtmlDocument({kind:'gift',username:'Mira',customCss:css});
    assert.ok(html.includes('class="alert-card card gift"'));
    assert.ok(html.includes('.alert-title'));
    assert.ok(html.includes('.alert-avatar'));
    assert.ok(html.includes('.alert-card::before'));
    assert.doesNotMatch(css, /url\(|@import/i);
  }
});
