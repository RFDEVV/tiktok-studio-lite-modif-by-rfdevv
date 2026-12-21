'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const install = require('../app/runtime/process_errors.js');

test('process errors distinguish rejected tasks from fatal shutdown and prevent re-entry', async () => {
  const proc = new EventEmitter();
  const logs = [], exits = [];
  let calls = 0;
  const fatal = install(proc, stage => logs.push(stage), async () => {
    calls++;
    throw new Error('shutdown failure');
  }, code => exits.push(code));
  proc.emit('unhandledRejection', Error('isolated'));
  assert.equal(calls, 0);
  assert.equal(fatal(), false);
  proc.emit('uncaughtException', Error('unexpected'));
  proc.emit('uncaughtException', Error('nested'));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(fatal(), true);
  assert.equal(calls, 1);
  assert.deepEqual(exits, [1]);
  assert.deepEqual(logs, ['process.unhandledRejection', 'process.uncaughtException',
    'process.uncaughtException', 'process.shutdown']);
});
