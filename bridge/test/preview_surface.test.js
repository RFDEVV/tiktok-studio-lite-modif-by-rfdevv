'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { displaySize, createDisplayScheduler } = require('../app/runtime/preview_surface.js');

function fixture() {
  const state = {mediaSdkReady:true, mediaServerPid:55, activeCanvasId:'main', stConnected:true,
    canvasWidth:1920, canvasHeight:1080, canvasFps:60, compactPreview:true};
  const calls = [];
  const ensure = createDisplayScheduler(state, async (w,h) => {
    calls.push([w,h]);
    if (state.rejectSmall && w < 1920) return false;
    Object.assign(state,{stTextureId:'test',stTextureWidth:w,stTextureHeight:h});
    return true;
  });
  return {state, calls, ensure};
}

test('display scaling preserves landscape, portrait and small canvases', () => {
  assert.deepEqual(displaySize(1920,1080,true),[960,540]);
  assert.deepEqual(displaySize(1080,1920,true),[396,704]);
  assert.deepEqual(displaySize(640,360,true),[640,360]);
  assert.deepEqual(displaySize(1920,1080,false),[1920,1080]);
});
test('one display request per canvas, output dimensions and FPS stay unchanged',async()=>{
  const {state,calls,ensure}=fixture();
  await Promise.all([ensure(1920,1080),ensure(1920,1080)]);
  assert.ok(await ensure(1920,1080));
  assert.deepEqual(calls,[[960,540]]);
  state.activeCanvasId='new';
  await ensure(1920,1080);
  assert.equal(calls.length,2);
  assert.deepEqual([state.canvasWidth,state.canvasHeight,state.canvasFps],[1920,1080,60]);
});
test('a rejected compact display falls back once and stays native',async()=>{
  const {state,calls,ensure}=fixture();
  state.rejectSmall=true;
  assert.ok(await ensure(1920,1080));
  assert.ok(await ensure(1920,1080));
  assert.deepEqual(calls,[[960,540],[1920,1080]]);
});
test('changing preview preferences does not replace a live or recording surface',async()=>{
  for (const flag of ['activeStreamId','activeRecordStreamId','isStreaming','isRecording']){
    const {state,calls,ensure}=fixture();
    await ensure(1920,1080);
    state[flag]=true;
    state.compactPreview=false;
    await ensure(1920,1080);
    assert.equal(calls.length,1);
    state[flag]=false;
    await ensure(1920,1080);
    assert.equal(calls.length,2);
  }
});
test('hiding preview does not re-enable the SDK or disable the program render clock', async()=>{
  const state = {mediaSdkReady:true};
  let calls=0;
  const rpc = require('../app/rpc/scene.js')({state,ensureHeadlessSharedTextureSurface:async()=>{calls++;}});
  await rpc['mediasdk.setPreviewEnabled']({enabled:false});
  assert.equal(calls,0);
  await rpc['mediasdk.setPreviewEnabled']({enabled:true});
  assert.equal(calls,1);
});

test('an outstanding compact request cannot reconfigure a restarted engine', async () => {
  const {state} = fixture();
  let attempts = 0;
  const ensure = createDisplayScheduler(state, async () => {
    attempts++;
    state.mediaServerPid++;
    return false;
  });
  assert.equal(await ensure(1920,1080),false);
  assert.equal(attempts,1);
  assert.equal(state.displayCanvasWidth,undefined);
});

test('live scene transitions preserve the display size until output ends', async () => {
  const {state,calls,ensure} = fixture();
  await ensure(1920,1080);
  state.isStreaming = true;
  state.activeCanvasId = 'portrait-overlay';
  state.compactPreview = false;
  await ensure(1920,1080);
  assert.deepEqual(calls,[[960,540],[960,540]]);
});
