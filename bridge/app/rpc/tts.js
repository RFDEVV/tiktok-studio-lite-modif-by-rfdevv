'use strict';

// Free online text-to-speech for Live comments: Google Translate voice and Microsoft Edge
// read-aloud neural voices. Audio is cached as mp3 under <userData>/tts_cache so repeated
// phrases (greetings, thank-yous) cost no network at all.

const crypto = require('node:crypto');
const fs = require('node:fs');
const https = require('node:https');
const path = require('node:path');
const tls = require('node:tls');

const EDGE_TOKEN = '6A5AA1D4EAFF4E9FB37E23D68491D6F4';
const EDGE_VERSION = '1-143.0.3650.75';
let edgeClockSkewMs = 0;
const EDGE_HOST = 'speech.platform.bing.com';
const EDGE_USER_AGENT =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0';
const MAX_TEXT = 300;
const MAX_CACHE_FILES = 64;
const MAX_CACHE_BYTES = 50 * 1024 * 1024;
const MAX_AUDIO_BYTES = 4 * 1024 * 1024;
const NETWORK_TIMEOUT_MS = 12000;

const EDGE_VOICES = [
  { id: 'id-ID-GadisNeural', label: 'Gadis (Indonesia, perempuan)', lang: 'id-ID', gender: 'female' },
  { id: 'id-ID-ArdiNeural', label: 'Ardi (Indonesia, pria)', lang: 'id-ID', gender: 'male' },
  { id: 'ja-JP-NanamiNeural', label: 'Nanami (Jepang, gaya anime)', lang: 'ja-JP', gender: 'female' },
  { id: 'ja-JP-KeitaNeural', label: 'Keita (Jepang, pria)', lang: 'ja-JP', gender: 'male' },
  { id: 'ko-KR-SunHiNeural', label: 'SunHi (Korea, perempuan)', lang: 'ko-KR', gender: 'female' },
  { id: 'en-US-AnaNeural', label: 'Ana (Inggris, anak)', lang: 'en-US', gender: 'female' },
  { id: 'en-US-GuyNeural', label: 'Guy (Inggris, pria)', lang: 'en-US', gender: 'male' },
  { id: 'en-US-JennyNeural', label: 'Jenny (Inggris, perempuan)', lang: 'en-US', gender: 'female' },
];

function sanitizeText(raw) {
  let text = String(raw ?? '')
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u001f\u007f]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  if (text.length > MAX_TEXT) {
    const cut = text.slice(0, MAX_TEXT);
    const lastSpace = cut.lastIndexOf(' ');
    text = (lastSpace > MAX_TEXT * 0.6 ? cut.slice(0, lastSpace) : cut).trim();
  }
  return text;
}

function clampInt(value, min, max, fallback) {
  const n = Math.round(Number(value));
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, n));
}

function normalizeParams(params) {
  const p = params && typeof params === 'object' ? params : {};
  const engine = p.engine === 'edge' ? 'edge' : 'google';
  return {
    engine,
    text: sanitizeText(p.text),
    voice: String(p.voice || (engine === 'edge' ? 'id-ID-GadisNeural' : 'id')).slice(0, 64),
    lang: String(p.lang || 'id').slice(0, 12),
    rate: clampInt(p.rate, -50, 100, 0),
    pitch: clampInt(p.pitch, -50, 50, 0),
    volume: clampInt(p.volume, 0, 100, 100),
  };
}

function cacheKey(n) {
  return crypto
    .createHash('sha1')
    .update(JSON.stringify([n.engine, n.voice, n.lang, n.rate, n.pitch, n.text]))
    .digest('hex');
}

function chunkText(text, max = 190) {
  const words = text.split(' ');
  const chunks = [];
  let cur = '';
  for (const word of words) {
    if (word.length > max) {
      if (cur) chunks.push(cur);
      cur = '';
      for (let i = 0; i < word.length; i += max) chunks.push(word.slice(i, i + max));
      continue;
    }
    const next = cur ? `${cur} ${word}` : word;
    if (next.length > max) {
      chunks.push(cur);
      cur = word;
    } else {
      cur = next;
    }
  }
  if (cur) chunks.push(cur);
  return chunks;
}

function escapeXml(s) {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function signed(n, unit) {
  return `${n >= 0 ? '+' : ''}${n}${unit}`;
}

function buildSsml(n) {
  const hz = Math.round(n.pitch * 0.8);
  const vol = n.volume - 100;
  return (
    "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='en-US'>" +
    `<voice name='${escapeXml(n.voice)}'>` +
    `<prosody pitch='${signed(hz, 'Hz')}' rate='${signed(n.rate, '%')}' volume='${signed(vol, '%')}'>` +
    `${escapeXml(n.text)}</prosody></voice></speak>`
  );
}

function secMsGec(nowMs = Date.now() + edgeClockSkewMs) {
  let ticks = Math.floor(nowMs / 1000) + 11644473600;
  ticks -= ticks % 300;
  const filetime = BigInt(ticks) * 10000000n;
  return crypto
    .createHash('sha256')
    .update(`${filetime}${EDGE_TOKEN}`, 'ascii')
    .digest('hex')
    .toUpperCase();
}

function httpsGetBinary(url, headers, timeoutMs = NETWORK_TIMEOUT_MS) {
  return new Promise((resolve, reject) => {
    const req = https.get(url, { headers, timeout: timeoutMs }, (res) => {
      if (res.statusCode !== 200) {
        res.resume();
        reject(new Error(`TTS server answered HTTP ${res.statusCode}`));
        return;
      }
      const parts = [];
      let size = 0;
      res.on('data', (c) => {
        size += c.length;
        if (size > MAX_AUDIO_BYTES) {
          req.destroy(new Error('TTS audio too large'));
          return;
        }
        parts.push(c);
      });
      res.on('end', () => resolve(Buffer.concat(parts)));
      res.on('error', reject);
    });
    req.on('timeout', () => req.destroy(new Error('TTS request timed out')));
    req.on('error', reject);
  });
}

async function googleSynthesize(n, deps) {
  const get = deps.httpsGetBinary || httpsGetBinary;
  const lang = n.lang || 'id';
  const speed = n.rate <= -25 ? '0.5' : '1';
  const buffers = [];
  const chunks = chunkText(n.text);
  for (let i = 0; i < chunks.length; i++) {
    const q = new URLSearchParams({
      ie: 'UTF-8',
      q: chunks[i],
      tl: lang,
      client: 'tw-ob',
      total: String(chunks.length),
      idx: String(i),
      textlen: String(chunks[i].length),
      ttsspeed: speed,
    });
    buffers.push(
      await get(`https://translate.google.com/translate_tts?${q.toString()}`, {
        'User-Agent': EDGE_USER_AGENT,
        Referer: 'https://translate.google.com/',
      }),
    );
  }
  return Buffer.concat(buffers);
}

function wsFrame(opcode, payload) {
  const len = payload.length;
  let header;
  if (len < 126) {
    header = Buffer.from([0x80 | opcode, 0x80 | len]);
  } else if (len < 65536) {
    header = Buffer.alloc(4);
    header[0] = 0x80 | opcode;
    header[1] = 0x80 | 126;
    header.writeUInt16BE(len, 2);
  } else {
    header = Buffer.alloc(10);
    header[0] = 0x80 | opcode;
    header[1] = 0x80 | 127;
    header.writeBigUInt64BE(BigInt(len), 2);
  }
  const mask = crypto.randomBytes(4);
  const body = Buffer.from(payload);
  for (let i = 0; i < body.length; i++) body[i] ^= mask[i & 3];
  return Buffer.concat([header, mask, body]);
}

// Parses as many complete frames as `buf` holds. Returns { frames, rest }.
function parseWsFrames(buf) {
  const frames = [];
  let off = 0;
  while (buf.length - off >= 2) {
    const opcode = buf[off] & 0x0f;
    let len = buf[off + 1] & 0x7f;
    let head = 2;
    if (len === 126) {
      if (buf.length - off < 4) break;
      len = buf.readUInt16BE(off + 2);
      head = 4;
    } else if (len === 127) {
      if (buf.length - off < 10) break;
      const big = buf.readBigUInt64BE(off + 2);
      if (big > BigInt(MAX_AUDIO_BYTES)) throw new Error('TTS frame too large');
      len = Number(big);
      head = 10;
    }
    if (buf.length - off < head + len) break;
    frames.push({ opcode, payload: buf.subarray(off + head, off + head + len) });
    off += head + len;
  }
  return { frames, rest: buf.subarray(off) };
}

async function edgeSynthesize(n, deps) {
  if (deps.edgeSynthesize) return deps.edgeSynthesize(n);
  try {
    return await edgeAttempt(n);
  } catch (e) {
    // A wrong PC clock makes the token invalid (HTTP 403). The refusal carries the
    // server time, so correct for the skew once and retry.
    if (e && e.serverDateMs && Math.abs(e.serverDateMs - Date.now()) > 60000) {
      edgeClockSkewMs = e.serverDateMs - Date.now();
      return edgeAttempt(n);
    }
    throw e;
  }
}

function edgeAttempt(n) {
  return new Promise((resolve, reject) => {
    const connectionId = crypto.randomBytes(16).toString('hex');
    const reqPath =
      `/consumer/speech/synthesize/readaloud/edge/v1?TrustedClientToken=${EDGE_TOKEN}` +
      `&ConnectionId=${connectionId}&Sec-MS-GEC=${secMsGec()}&Sec-MS-GEC-Version=${EDGE_VERSION}`;
    const key = crypto.randomBytes(16).toString('base64');
    const expectedAccept = crypto
      .createHash('sha1')
      .update(`${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`)
      .digest('base64');
    const sock = tls.connect({ host: EDGE_HOST, port: 443, servername: EDGE_HOST });
    sock.setTimeout(NETWORK_TIMEOUT_MS);
    const audio = [];
    let audioBytes = 0;
    let upgraded = false;
    let buffered = Buffer.alloc(0);
    let done = false;

    const finish = (err, result) => {
      if (done) return;
      done = true;
      try {
        sock.destroy();
      } catch {
        // Socket already closed.
      }
      if (err) reject(err);
      else resolve(result);
    };

    sock.on('timeout', () => finish(new Error('Edge TTS timed out')));
    sock.on('error', (e) => finish(e));
    sock.on('close', () => finish(new Error('Edge TTS connection closed early')));
    sock.on('secureConnect', () => {
      sock.write(
        [
          `GET ${reqPath} HTTP/1.1`,
          `Host: ${EDGE_HOST}`,
          'Upgrade: websocket',
          'Connection: Upgrade',
          `Sec-WebSocket-Key: ${key}`,
          'Sec-WebSocket-Version: 13',
          'Origin: chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold',
          'Accept-Encoding: identity',
          'Accept-Language: en-US,en;q=0.9',
          `Cookie: muid=${crypto.randomBytes(16).toString('hex').toUpperCase()};`,
          `User-Agent: ${EDGE_USER_AGENT}`,
          'Pragma: no-cache',
          'Cache-Control: no-cache',
          '',
          '',
        ].join('\r\n'),
      );
    });
    sock.on('data', (chunk) => {
      try {
        buffered = Buffer.concat([buffered, chunk]);
        if (!upgraded) {
          const end = buffered.indexOf('\r\n\r\n');
          if (end === -1) return;
          const head = buffered.subarray(0, end).toString('latin1');
          if (!/^HTTP\/1\.1 101/.test(head) || !head.includes(expectedAccept)) {
            const err = new Error(`Edge TTS handshake refused: ${head.split('\r\n')[0]}`);
            const dm = /^date:\s*(.+)$/im.exec(head);
            const ms = dm ? Date.parse(dm[1]) : NaN;
            if (Number.isFinite(ms)) err.serverDateMs = ms;
            finish(err);
            return;
          }
          upgraded = true;
          buffered = buffered.subarray(end + 4);
          const stamp = new Date().toUTCString();
          sock.write(
            wsFrame(
              0x1,
              Buffer.from(
                `X-Timestamp:${stamp}\r\nContent-Type:application/json; charset=utf-8\r\nPath:speech.config\r\n\r\n` +
                  '{"context":{"synthesis":{"audio":{"metadataoptions":{"sentenceBoundaryEnabled":"false","wordBoundaryEnabled":"false"},"outputFormat":"audio-24khz-48kbitrate-mono-mp3"}}}}',
                'utf8',
              ),
            ),
          );
          sock.write(
            wsFrame(
              0x1,
              Buffer.from(
                `X-RequestId:${crypto.randomBytes(16).toString('hex')}\r\nContent-Type:application/ssml+xml\r\nX-Timestamp:${stamp}Z\r\nPath:ssml\r\n\r\n${buildSsml(n)}`,
                'utf8',
              ),
            ),
          );
        }
        const { frames, rest } = parseWsFrames(buffered);
        buffered = rest;
        for (const f of frames) {
          if (f.opcode === 0x2) {
            const headLen = f.payload.readUInt16BE(0);
            const headers = f.payload.subarray(2, 2 + headLen).toString('utf8');
            if (headers.includes('Path:audio')) {
              const body = f.payload.subarray(2 + headLen);
              audioBytes += body.length;
              if (audioBytes > MAX_AUDIO_BYTES) {
                finish(new Error('TTS audio too large'));
                return;
              }
              audio.push(Buffer.from(body));
            }
          } else if (f.opcode === 0x1) {
            if (f.payload.toString('utf8').includes('Path:turn.end')) {
              finish(null, Buffer.concat(audio));
              return;
            }
          } else if (f.opcode === 0x8) {
            finish(new Error('Edge TTS closed by server'));
            return;
          } else if (f.opcode === 0x9) {
            sock.write(wsFrame(0xa, f.payload));
          }
        }
      } catch (e) {
        finish(e);
      }
    });
  });
}

function pruneCache(dir) {
  try {
    const files = fs
      .readdirSync(dir)
      .filter((f) => f.endsWith('.mp3'))
      .map((f) => {
        const st = fs.statSync(path.join(dir, f));
        return { f, size: st.size, at: st.mtimeMs };
      })
      .sort((a, b) => a.at - b.at);
    let total = files.reduce((s, x) => s + x.size, 0);
    while (files.length > MAX_CACHE_FILES || total > MAX_CACHE_BYTES) {
      const old = files.shift();
      if (!old) break;
      total -= old.size;
      fs.rmSync(path.join(dir, old.f), { force: true });
    }
  } catch {
    // Cache pruning is best-effort.
  }
}

const p0 = (params) => (params && typeof params === 'object' ? params : {});

module.exports = function createTtsRpcHandlers(ctx) {
  const deps = ctx.ttsDeps || {};
  const cacheDir = path.join(ctx.userDataDir, 'tts_cache');
  let inflight = 0;

  return {
    'tts.listVoices': async () => ({
      ok: true,
      engines: [
        { id: 'google', label: 'Google (online, gratis)', voices: [{ id: 'id', label: 'Google Indonesia' }] },
        { id: 'edge', label: 'Microsoft Edge (online, gratis)', voices: EDGE_VOICES },
      ],
    }),

    'tts.synthesize': async (params) => {
      const n = normalizeParams(params);
      if (!n.text) return { ok: false, error: 'Empty text' };
      fs.mkdirSync(cacheDir, { recursive: true });
      const file = path.join(cacheDir, `${cacheKey(n)}.mp3`);
      if (fs.existsSync(file) && fs.statSync(file).size > 0) {
        const now = new Date();
        try {
          fs.utimesSync(file, now, now);
        } catch {
          // Touching is only used for LRU ordering.
        }
        return { ok: true, path: file, mime: 'audio/mpeg', engine: n.engine, cached: true };
      }
      if (inflight >= 3) return { ok: false, error: 'TTS busy' };
      inflight++;
      try {
        let data;
        let usedEngine = n.engine;
        let warning = '';
        if (n.engine === 'edge') {
          try {
            data = await edgeSynthesize(n, deps);
            if (!data || data.length < 64) throw new Error('Edge returned no audio');
          } catch (edgeErr) {
            // Never leave the stream silent: fall back to the free Google voice.
            warning = String((edgeErr && edgeErr.message) || edgeErr).slice(0, 160);
            if (p0(params).fallback === false) throw edgeErr;
            data = await googleSynthesize({ ...n, lang: n.lang.split('-')[0] === n.lang ? n.lang : n.lang }, deps);
            usedEngine = 'google';
          }
        } else {
          data = await googleSynthesize(n, deps);
        }
        if (!data || data.length < 64) throw new Error('TTS returned no audio');
        const tmp = `${file}.part`;
        fs.writeFileSync(tmp, data);
        fs.renameSync(tmp, file);
        pruneCache(cacheDir);
        return { ok: true, path: file, mime: 'audio/mpeg', engine: usedEngine, cached: false, warning };
      } catch (e) {
        return { ok: false, error: String((e && e.message) || e).slice(0, 200) };
      } finally {
        inflight--;
      }
    },
  };
};

module.exports.__test = {
  sanitizeText,
  normalizeParams,
  cacheKey,
  chunkText,
  buildSsml,
  secMsGec,
  wsFrame,
  parseWsFrames,
  googleSynthesize,
  EDGE_VOICES,
};
