'use strict';

// Provenance: TikTok LIVE Studio 1.41.2
// - resources/app/electron/main-bundle.js (ls_rtmp.STREAM_TYPE, ls_rtmp.ABRSTRATEGY_TYPE)
// - resources/app/static/js/async/8504.a255e9e0.js (push_stream_protocol_config, oe, oi, or, s_)

const STREAM_TYPE_LIVE_RTMP = 1;
const STREAM_TYPE_LIVE_BYTE_RTMP = 6;
const STREAM_TYPE_LIVE_BYTE_RTMPQ = 7;
const STREAM_TYPE_LIVE_BYTE_RTMPS = 8;
const STREAM_TYPE_ANCHOR_NET = 12;
const ABR_STRATEGY_COMMON = 1;
const AUDIO_TRACK_0 = 0;
const TIKTOK_STUDIO_PC_AID = 8311;

const PUSH_PROTOCOL_CONFIG = {
  rtmp: { disable: false, retryTimes: 5, retryInterval: 5 },
  rtmps: { disable: true, retryTimes: 1, retryInterval: 5 },
  rtmpq: { disable: false, retryTimes: 1, retryInterval: 5 },
};

/**
 * Builds the HTTPDNS + SelectNodeRequest JSON body for TikTok ingest edge node selection.
 * @param {string} hostname
 * @param {string} semicolonIps
 * @returns {string}
 */
function buildHttpDnsRequestJson(hostname, semicolonIps) {
  const host = String(hostname || '').trim();
  const seen = new Set();
  const uniqueIps = [];
  for (const part of String(semicolonIps || '').split(';')) {
    const ip = part.trim();
    if (ip.length > 0 && !seen.has(ip)) {
      seen.add(ip);
      uniqueIps.push(ip);
    }
  }
  const ipsMap = {};
  if (host.length > 0) {
    ipsMap[host] = uniqueIps;
  }
  return JSON.stringify({
    HTTPDNSRequest: {
      Enabled: true,
      DomainNames: host.length > 0 ? [host] : [],
      IsNeedIPV6: true,
    },
    SelectNodeRequest: {
      Enabled: true,
      IsNeedIPV6: true,
      IPs: ipsMap,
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
}

function extractScheme(rawUrl) {
  const idx = rawUrl.indexOf('://');
  if (idx <= 0) return '';
  return rawUrl.slice(0, idx).toLowerCase();
}

function replaceOrAppendPriParam(rawUrl, priValue) {
  const hashIdx = rawUrl.indexOf('#');
  const beforeHash = hashIdx >= 0 ? rawUrl.slice(0, hashIdx) : rawUrl;
  const hashPart = hashIdx >= 0 ? rawUrl.slice(hashIdx) : '';
  const qIdx = beforeHash.indexOf('?');
  if (qIdx < 0) {
    return `${beforeHash}?pri=${priValue}${hashPart}`;
  }
  const base = beforeHash.slice(0, qIdx);
  const query = beforeHash.slice(qIdx + 1);
  const kept = [];
  for (const pair of query.split('&')) {
    if (pair.length === 0) continue;
    const eq = pair.indexOf('=');
    const key = eq >= 0 ? pair.slice(0, eq) : pair;
    if (key !== 'pri') {
      kept.push(pair);
    }
  }
  kept.push(`pri=${priValue}`);
  return `${base}?${kept.join('&')}${hashPart}`;
}

/**
 * Classifies a TikTok push URL into MediaSDK streamInfo fields (matching oe() in 8504.a255e9e0.js).
 * Returns empty string if URL is empty or protocol is disabled.
 * @param {string} rawUrl
 * @param {number} netMode
 * @param {number} nowMs
 * @param {string} cdnIpsSemicolon
 * @returns {string}
 */
function classifyPushUrlJson(rawUrl, netMode, nowMs, cdnIpsSemicolon) {
  const trimmed = String(rawUrl || '').trim();
  if (trimmed.length === 0) return '';
  const scheme = extractScheme(trimmed);
  if (scheme !== 'rtmp' && scheme !== 'rtmps' && scheme !== 'rtmpq') {
    return '';
  }
  const protoCfg = PUSH_PROTOCOL_CONFIG[scheme];
  if (!protoCfg || protoCfg.disable) {
    return '';
  }

  let finalUrl = trimmed;
  let streamType = STREAM_TYPE_LIVE_BYTE_RTMP;
  if (scheme === 'rtmp') {
    streamType = STREAM_TYPE_LIVE_RTMP;
    const pri = String(Math.trunc(nowMs));
    finalUrl = replaceOrAppendPriParam(trimmed, pri);
  } else if (scheme === 'rtmps') {
    streamType = netMode === 1 ? STREAM_TYPE_ANCHOR_NET : STREAM_TYPE_LIVE_BYTE_RTMPS;
  } else if (scheme === 'rtmpq') {
    streamType = STREAM_TYPE_LIVE_BYTE_RTMPQ;
  }

  const parts = finalUrl.split('/');
  if (parts.length < 4) {
    return '';
  }
  const baseUrl = parts.slice(0, -1).join('/');
  const streamKey = parts[parts.length - 1];

  return JSON.stringify({
    fullUrl: finalUrl,
    url: baseUrl,
    key: streamKey,
    reconnectCount: protoCfg.retryTimes,
    reconnectTime: protoCfg.retryInterval,
    type: streamType,
    cdnIps: String(cdnIpsSemicolon || ''),
  });
}

/**
 * Builds the official TikTok LIVE Studio keyframe SEI JSON payload (aid: 8311).
 * @param {string} uid
 * @param {string} roomId
 * @param {number} nowMs
 * @returns {string}
 */
function buildSeiPayloadJson(uid, roomId, nowMs) {
  const tsSec = Math.round(nowMs / 1000);
  return JSON.stringify({
    uid: String(uid || ''),
    roomId: String(roomId || ''),
    aid: TIKTOK_STUDIO_PC_AID,
    timestamp: String(tsSec),
  });
}

/**
 * Builds the complete ls_rtmp.StartStream stream configuration JSON (matching oi()/or() in 8504.a255e9e0.js).
 * @param {string} inputJson
 * @returns {string}
 */
function buildStartStreamConfigJson(inputJson) {
  let inp;
  try {
    inp = JSON.parse(inputJson);
  } catch {
    return '';
  }
  if (!inp || typeof inp !== 'object' || !inp.streamId) {
    return '';
  }

  const streamId = String(inp.streamId);
  const roomId = String(inp.roomId || '');
  const uid = String(inp.uid || '');
  const nowMs = typeof inp.nowMs === 'number' && Number.isFinite(inp.nowMs) ? inp.nowMs : 0;
  const netMode = typeof inp.netMode === 'number' && Number.isFinite(inp.netMode) ? Math.trunc(inp.netMode) : 0;
  const cdnIps = String(inp.cdnIps || '');

  const primaryRaw = classifyPushUrlJson(String(inp.primaryPushUrl || ''), netMode, nowMs, cdnIps);
  const fallbackRaw = classifyPushUrlJson(String(inp.fallbackRtmpUrl || ''), 0, nowMs, cdnIps);
  const primaryObj = primaryRaw ? JSON.parse(primaryRaw) : null;
  const fallbackObj = fallbackRaw ? JSON.parse(fallbackRaw) : null;

  const chosenPrimary = primaryObj || fallbackObj;
  if (!chosenPrimary) {
    return '';
  }

  let urlParams = {};
  if (typeof inp.rtmpPushUrlParams === 'string' && inp.rtmpPushUrlParams.length > 0) {
    try {
      const parsed = JSON.parse(inp.rtmpPushUrlParams);
      if (parsed && typeof parsed === 'object') {
        urlParams = parsed;
      }
    } catch {
      urlParams = {};
    }
  }

  const vpaasConfig = urlParams.quic ? JSON.stringify(urlParams.quic) : '{}';
  const plainText = buildSeiPayloadJson(uid, roomId, nowMs);
  const bitrateKbps =
    typeof inp.bitrateKbps === 'number' && Number.isFinite(inp.bitrateKbps) && inp.bitrateKbps > 0
      ? Math.round(inp.bitrateKbps)
      : 8000;
  const minBitrateKbps = Math.round(Math.max(bitrateKbps / 2, 500));
  const audioBitrateKbps =
    typeof inp.audioBitrateKbps === 'number' && Number.isFinite(inp.audioBitrateKbps) && inp.audioBitrateKbps > 0
      ? Math.round(inp.audioBitrateKbps)
      : 160;
  const audioCodecName = String(inp.audioCodecName || 'aac');
  const width = typeof inp.width === 'number' && Number.isFinite(inp.width) ? Math.trunc(inp.width) : 1920;
  const height = typeof inp.height === 'number' && Number.isFinite(inp.height) ? Math.trunc(inp.height) : 1080;
  const isPortrait = height > width;
  const topicType = inp.isGameTopic ? 1 : 0;

  const streamInfo = {
    fullUrl: chosenPrimary.fullUrl,
    url: chosenPrimary.url,
    key: chosenPrimary.key,
    reconnectCount: chosenPrimary.reconnectCount,
    reconnectTime: chosenPrimary.reconnectTime,
    type: chosenPrimary.type,
    cdnIps: chosenPrimary.cdnIps,
    cipher: roomId,
    plainText: plainText,
    delay: 0,
    vpaasConfig: vpaasConfig,
  };

  if (
    urlParams.PushBase &&
    urlParams.PushBase.support_low_latency &&
    urlParams.PushBase.rtp_token_map
  ) {
    streamInfo.rtpTokenMap = JSON.stringify(urlParams.PushBase.rtp_token_map);
  }

  const isPrimaryAlreadyPlainRtmp = chosenPrimary.type === STREAM_TYPE_LIVE_RTMP;
  const fallbackStreamInfo =
    isPrimaryAlreadyPlainRtmp || !fallbackObj
      ? null
      : {
          fullUrl: fallbackObj.fullUrl,
          url: fallbackObj.url,
          key: fallbackObj.key,
          reconnectCount: fallbackObj.reconnectCount,
          reconnectTime: fallbackObj.reconnectTime,
          type: fallbackObj.type,
          cdnIps: fallbackObj.cdnIps,
          cipher: streamId,
          plainText: plainText,
          delay: 0,
          vpaasConfig: vpaasConfig,
        };

  return JSON.stringify({
    streamId: streamId,
    streamInfo: streamInfo,
    topicType: topicType,
    videoModelId: 0,
    videoCodec: {
      bitrate: bitrateKbps,
    },
    audioCodec: {
      codecName: audioCodecName,
      bitrate: audioBitrateKbps,
    },
    strategy: {
      strategy: ABR_STRATEGY_COMMON,
      minBitrate: minBitrateKbps,
    },
    audioTrack: AUDIO_TRACK_0,
    fallbackStreamInfo: fallbackStreamInfo,
    flvMetadataOrientation: isPortrait ? 'vertical' : 'horizontal',
  });
}

module.exports = {
  buildHttpDnsRequestJson,
  classifyPushUrlJson,
  buildSeiPayloadJson,
  buildStartStreamConfigJson,
};
