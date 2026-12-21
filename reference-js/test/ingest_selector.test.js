'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const {
  buildHttpDnsRequestJson,
  classifyPushUrlJson,
  buildSeiPayloadJson,
  buildStartStreamConfigJson,
} = require('../src/ingest_selector.js');

test('buildHttpDnsRequestJson constructs exact MediaSDK SelectNodeRequest payload', () => {
  const raw = buildHttpDnsRequestJson('push-rtmp-l11.tiktokcdn.com', '1.1.1.1;8.8.8.8;1.1.1.1');
  const parsed = JSON.parse(raw);
  assert.deepEqual(parsed, {
    HTTPDNSRequest: {
      Enabled: true,
      DomainNames: ['push-rtmp-l11.tiktokcdn.com'],
      IsNeedIPV6: true,
    },
    SelectNodeRequest: {
      Enabled: true,
      IsNeedIPV6: true,
      IPs: {
        'push-rtmp-l11.tiktokcdn.com': ['1.1.1.1', '8.8.8.8'],
      },
    },
    GetDomainInfosRequest: {
      Enabled: true,
    },
    RecommendSettingsRequest: {
      Enabled: true,
      BusinessInfo: {
        ProjectKeys: ['mediasdk'],
      },
    },
  });
});

test('classifyPushUrlJson handles rtmpq QUIC URLs and splits base url and stream key', () => {
  const out = JSON.parse(
    classifyPushUrlJson(
      'rtmpq://push-quic.tiktokcdn.com/game/stream-999?token=xyz',
      0,
      1700000000123,
      '203.0.113.10;203.0.113.11'
    )
  );
  assert.equal(out.type, 7); // ls_rtmp.STREAM_TYPE.STREAM_LIVE_BYTE_RTMPQ (verified main-bundle.js 1.41.2)
  assert.equal(out.fullUrl, 'rtmpq://push-quic.tiktokcdn.com/game/stream-999?token=xyz');
  assert.equal(out.url, 'rtmpq://push-quic.tiktokcdn.com/game');
  assert.equal(out.key, 'stream-999?token=xyz');
  assert.equal(out.reconnectCount, 1);
  assert.equal(out.reconnectTime, 5);
  assert.equal(out.cdnIps, '203.0.113.10;203.0.113.11');
});

test('classifyPushUrlJson replaces existing pri param on rtmp:// while preserving other params', () => {
  const out = JSON.parse(
    classifyPushUrlJson(
      'rtmp://push.tiktokv.com/live/stream-abc?token=keepme&pri=1000001',
      0,
      1700000055000,
      '198.51.100.5'
    )
  );
  assert.equal(out.type, 1); // STREAM_LIVE_RTMP
  assert.equal(out.fullUrl, 'rtmp://push.tiktokv.com/live/stream-abc?token=keepme&pri=1700000055000');
  assert.equal(out.reconnectCount, 5);
  assert.equal(out.reconnectTime, 5);
});

test('classifyPushUrlJson rejects rtmps:// because push_stream_protocol_config disables rtmps by default', () => {
  const out = classifyPushUrlJson('rtmps://push.tiktokv.com/live/stream-sec', 0, 1700000000000, '');
  assert.equal(out, '');
});

test('buildSeiPayloadJson emits aid 8311 official TikTok LIVE Studio keyframe identity', () => {
  const sei = JSON.parse(buildSeiPayloadJson('7123456', '7399999', 1700000123999));
  assert.deepEqual(sei, {
    uid: '7123456',
    roomId: '7399999',
    aid: 8311,
    timestamp: '1700000124',
  });
});

test('buildStartStreamConfigJson builds primary rtmpq + fallback rtmp stream config and handles malformed params safely', () => {
  const cfg = JSON.parse(
    buildStartStreamConfigJson(
      JSON.stringify({
        streamId: 'str_101',
        roomId: 'room_202',
        uid: 'uid_303',
        nowMs: 1700000000000,
        primaryPushUrl: 'rtmpq://quic.tiktokcdn.com/live/key1?sig=1',
        fallbackRtmpUrl: 'rtmp://rtmp.tiktokcdn.com/live/key1?sig=1',
        rtmpPushUrlParams: '{"quic":{"enable_bbr":1},"PushBase":{"support_low_latency":true,"rtp_token_map":{"v":"tok"}}}',
        bitrateKbps: 6000,
        audioBitrateKbps: 160,
        audioCodecName: 'aac',
        width: 1920,
        height: 1080,
        isGameTopic: true,
        netMode: 0,
        cdnIps: '203.0.113.1;203.0.113.2',
      })
    )
  );

  assert.equal(cfg.streamId, 'str_101');
  assert.equal(cfg.topicType, 1);
  assert.equal(cfg.flvMetadataOrientation, 'horizontal');
  assert.equal(cfg.strategy.strategy, 1); // ls_rtmp.ABRSTRATEGY_TYPE.ABR_COMMON (verified main-bundle.js 1.41.2)
  assert.equal(cfg.strategy.minBitrate, 3000);
  assert.equal(cfg.streamInfo.type, 7);
  assert.equal(cfg.streamInfo.vpaasConfig, '{"enable_bbr":1}');
  assert.equal(cfg.streamInfo.rtpTokenMap, '{"v":"tok"}');
  assert.ok(cfg.fallbackStreamInfo);
  assert.equal(cfg.fallbackStreamInfo.type, 1);

  // Portrait + malformed rtmpPushUrlParams falls back cleanly to "{}"
  const cfgPortrait = JSON.parse(
    buildStartStreamConfigJson(
      JSON.stringify({
        streamId: 'str_102',
        roomId: 'room_202',
        uid: 'uid_303',
        nowMs: 1700000000000,
        primaryPushUrl: '',
        fallbackRtmpUrl: 'rtmp://rtmp.tiktokcdn.com/live/key2',
        rtmpPushUrlParams: '{not-valid-json',
        bitrateKbps: 800,
        audioBitrateKbps: 128,
        audioCodecName: 'aac',
        width: 1080,
        height: 1920,
        isGameTopic: false,
        netMode: 0,
        cdnIps: '',
      })
    )
  );
  assert.equal(cfgPortrait.flvMetadataOrientation, 'vertical');
  assert.equal(cfgPortrait.strategy.minBitrate, 500);
  assert.equal(cfgPortrait.streamInfo.vpaasConfig, '{}');
  assert.equal(cfgPortrait.fallbackStreamInfo, null);
});
