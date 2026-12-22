'use strict';

const fs = require('node:fs');
const path = require('node:path');
const {
  extractMediasdkProto,
  resolveDefaultMainBundle,
} = require('../../scripts/extract_mediasdk_proto.js');

function findMainBundlePath() {
  const fromEnv = process.env.TTL_SOURCE_DIR && process.env.TTL_SOURCE_DIR.trim();
  if (fromEnv) {
    const direct = fromEnv.toLowerCase().endsWith('main-bundle.js')
      ? fromEnv
      : path.join(fromEnv, 'resources', 'app', 'electron', 'main-bundle.js');
    if (fs.existsSync(direct)) {
      return direct;
    }
  }
  const resolved = resolveDefaultMainBundle();
  if (resolved && fs.existsSync(resolved)) {
    return resolved;
  }
  return null;
}

function ensureProtoJsonPathOrSkip(t) {
  const protoPath = path.resolve(__dirname, '../proto/mediasdk_proto.json');
  if (fs.existsSync(protoPath)) {
    return protoPath;
  }
  if (process.env.TTL_PROJECT_ROOT) {
    const staged = path.join(process.env.TTL_PROJECT_ROOT, '.runtime', 'resources', 'app', 'proto', 'mediasdk_proto.json');
    if (fs.existsSync(staged)) return staged;
  }
  const bundlePath = findMainBundlePath();
  if (!bundlePath) {
    t.skip(
      'main-bundle.js tidak ditemukan (set TTL_SOURCE_DIR atau install TikTok LIVE Studio)'
    );
    return null;
  }
  extractMediasdkProto(bundlePath, protoPath);
  return protoPath;
}

module.exports = {
  findMainBundlePath,
  ensureProtoJsonPathOrSkip,
};
