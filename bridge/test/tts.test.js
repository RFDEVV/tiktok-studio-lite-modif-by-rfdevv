'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const createTts = require('../app/rpc/tts.js');
const t = createTts.__test;

function tmpDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'ttl-tts-'));
}

test('sanitizeText strips control chars and truncates at a word boundary', () => {
  assert.equal(t.sanitizeText('  halo\u0000 \n dunia  '), 'halo dunia');
  const long = 'kata '.repeat(100);
  const out = t.sanitizeText(long);
  assert.ok(out.length <= 300);
  assert.ok(!out.endsWith(' '));
});

test('normalizeParams clamps values and defaults per engine', () => {
  const n = t.normalizeParams({ engine: 'edge', text: 'x', rate: 999, pitch: -999, volume: 500 });
  assert.equal(n.voice, 'id-ID-GadisNeural');
  assert.equal(n.rate, 100);
  assert.equal(n.pitch, -50);
  assert.equal(n.volume, 100);
  assert.equal(t.normalizeParams({ text: 'x' }).engine, 'google');
});

test('cache key is stable and sensitive to every voice parameter', () => {
  const a = t.normalizeParams({ engine: 'edge', text: 'hai' });
  const b = t.normalizeParams({ engine: 'edge', text: 'hai' });
  assert.equal(t.cacheKey(a), t.cacheKey(b));
  assert.notEqual(t.cacheKey(a), t.cacheKey({ ...a, pitch: 10 }));
  assert.notEqual(t.cacheKey(a), t.cacheKey({ ...a, voice: 'id-ID-ArdiNeural' }));
});

test('chunkText respects the limit and keeps all words', () => {
  const text = Array.from({ length: 120 }, (_, i) => `w${i}`).join(' ');
  const chunks = t.chunkText(text, 50);
  assert.ok(chunks.every((c) => c.length <= 50));
  assert.equal(chunks.join(' '), text);
  assert.deepEqual(t.chunkText('a'.repeat(120), 50).map((c) => c.length), [50, 50, 20]);
});

test('SSML escapes markup and carries prosody', () => {
  const ssml = t.buildSsml(
    t.normalizeParams({ engine: 'edge', text: 'a <b> & "c"', rate: 20, pitch: 10, volume: 80 }),
  );
  assert.ok(ssml.includes('a &lt;b&gt; &amp; &quot;c&quot;'));
  assert.ok(ssml.includes("rate='+20%'"));
  assert.ok(ssml.includes("pitch='+8Hz'"));
  assert.ok(ssml.includes("volume='-20%'"));
});

test('Sec-MS-GEC is a 64 char uppercase hex and stable inside a 5 minute window', () => {
  const base = Date.UTC(2026, 0, 1, 0, 0, 0);
  const a = t.secMsGec(base + 1000);
  assert.match(a, /^[0-9A-F]{64}$/);
  assert.equal(a, t.secMsGec(base + 200000));
  assert.notEqual(a, t.secMsGec(base + 400000));
});

test('websocket frames round trip through the parser (server side unmasked)', () => {
  const payload = Buffer.from('hello');
  const server = Buffer.concat([Buffer.from([0x81, payload.length]), payload]);
  const { frames, rest } = t.parseWsFrames(Buffer.concat([server, Buffer.from([0x81])]));
  assert.equal(frames.length, 1);
  assert.equal(frames[0].payload.toString(), 'hello');
  assert.equal(rest.length, 1);
  const masked = t.wsFrame(0x1, payload);
  assert.equal(masked[1] & 0x80, 0x80);
});

test('synthesize caches audio and serves the second call from disk', async () => {
  const dir = tmpDir();
  let calls = 0;
  const handlers = createTts({
    userDataDir: dir,
    ttsDeps: {
      httpsGetBinary: async () => {
        calls++;
        return Buffer.alloc(200, 7);
      },
    },
  });
  const first = await handlers['tts.synthesize']({ engine: 'google', text: 'selamat datang' });
  assert.equal(first.ok, true);
  assert.equal(first.cached, false);
  const second = await handlers['tts.synthesize']({ engine: 'google', text: 'selamat datang' });
  assert.equal(second.cached, true);
  assert.equal(calls, 1);
  assert.ok(fs.existsSync(second.path));
  fs.rmSync(dir, { recursive: true, force: true });
});

test('synthesize reports network failures without throwing', async () => {
  const dir = tmpDir();
  const handlers = createTts({
    userDataDir: dir,
    ttsDeps: {
      httpsGetBinary: async () => {
        throw new Error('offline');
      },
      edgeSynthesize: async () => {
        throw new Error('ws down');
      },
    },
  });
  const g = await handlers['tts.synthesize']({ engine: 'google', text: 'hai' });
  assert.deepEqual([g.ok, g.error], [false, 'offline']);
  const e = await handlers['tts.synthesize']({ engine: 'edge', text: 'hai', fallback: false });
  assert.deepEqual([e.ok, e.error], [false, 'ws down']);
  // With fallback enabled an Edge failure retries on Google instead of going silent.
  const fb = await handlers['tts.synthesize']({ engine: 'edge', text: 'halo lagi', lang: 'id' });
  assert.deepEqual([fb.ok, fb.error], [false, 'offline']);
  assert.equal((await handlers['tts.synthesize']({ text: '   ' })).ok, false);
  fs.rmSync(dir, { recursive: true, force: true });
});

test('listVoices exposes Gadis and Ardi for Edge', async () => {
  const handlers = createTts({ userDataDir: tmpDir() });
  const res = await handlers['tts.listVoices']();
  const edge = res.engines.find((x) => x.id === 'edge');
  assert.ok(edge.voices.some((v) => v.id === 'id-ID-GadisNeural'));
  assert.ok(edge.voices.some((v) => v.id === 'id-ID-ArdiNeural'));
});

test('edge failure falls back to Google audio and reports a warning', async () => {
  const dir = tmpDir();
  const handlers = createTts({
    userDataDir: dir,
    ttsDeps: {
      httpsGetBinary: async () => Buffer.alloc(200, 1),
      edgeSynthesize: async () => {
        throw new Error('403');
      },
    },
  });
  const r = await handlers['tts.synthesize']({ engine: 'edge', text: 'selamat datang', lang: 'id' });
  assert.equal(r.ok, true);
  assert.equal(r.engine, 'google');
  assert.equal(r.warning, '403');
  fs.rmSync(dir, { recursive: true, force: true });
});
