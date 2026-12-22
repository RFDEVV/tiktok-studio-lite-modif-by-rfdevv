const test = require('node:test');
const assert = require('node:assert/strict');
const { attachVisuals } = require('../app/runtime/visual_sources.js');

const canvas = { canvasId: 'c1', sceneInfo: {} };

test('a source rejected once by the canvas is retried before it is reported failed', async () => {
  const calls = [];
  const sdk = async (method, params) => {
    calls.push(method);
    if (method === 'ls_canvas.AddLayers' && calls.filter(c => c === method).length === 1) {
      throw new Error('MediaSDK ls_canvas.AddLayers failed');
    }
    return {};
  };
  assert.equal(await attachVisuals(sdk, canvas, false, ['v1']), null);
  assert.deepEqual(calls, ['ls_canvas.AddLayers', 'ls_canvas.AddLayers']);
});

test('a source that keeps failing is reported without affecting the others', async () => {
  const sdk = async (method, params) => {
    if (method === 'ls_canvas.AddLayers' && params.layerIds[0] === 'bad') {
      throw new Error('MediaSDK ls_canvas.AddLayers failed (code 7)');
    }
    return {};
  };
  const errors = await attachVisuals(sdk, canvas, false, ['ok', 'bad']);
  assert.deepEqual([...errors.keys()], ['bad']);
  assert.match(errors.get('bad').message, /code 7/);
});

test('a timeout is not retried because the engine may still be busy', async () => {
  let attempts = 0;
  const sdk = async () => {
    attempts += 1;
    throw new Error('MediaSDK ls_canvas.AddLayers timed out after 20000ms');
  };
  const errors = await attachVisuals(sdk, canvas, false, ['v1']);
  assert.equal(attempts, 1);
  assert.ok(errors.has('v1'));
});

test('late attachment on portrait does not delete or re-add an overlay', async () => {
  const layout = {canvasId:'tall',sceneInfo:{layoutMode:1}};
  let attempts = 0;
  const sdk = async (method, params) => {
    if (method === 'ls_layout.AddVisuals') return {failedVisualIds:['logo']};
    if (method === 'ls_layout.EnumVisuals') return {visualInfos:[{visualId:'logo'}]};
    assert.equal(params.canvasId, 'tall');
    attempts++;
    throw new Error('MediaSDK ls_canvas.AddLayers failed');
  };
  assert.equal(await attachVisuals(sdk,layout,true,['screen','logo']),null);
  assert.equal(attempts,0);
});
