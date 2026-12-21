'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const rpc = require('../app/rpc/stream.js');

async function fixture(allowed = true) {
  const calls = [], keys = new Map(), events = [];
  const state = { mediaSdkReady: true, webcastBaseUrl: 'https://webcast.tiktokv.com' };
  const ctx = {
    state, now: () => 1700000120000, liveIm: {stop() {}},
    syncSessionCookiesAcrossDomains: async () => {},
    electron: { globalShortcut: {
      register(key, fn) { if (keys.has(key)) return false; keys.set(key,fn); return true; },
      unregister(key) { keys.delete(key); },
    } },
    sendEvent: (name, data) => events.push([name,data]),
    async ttFetchJson(url, options) {
      if (url.endsWith('/create_info/')) return { status_code: 0, data: {can_show_fragment:allowed} };
      if (url.endsWith('/create/')) return { status_code: 0, data: {id_str:'111'} };
      if (url.endsWith('/ping/anchor/')) return {status_code:0};
      calls.push([url,options]);
      return ctx.reply || {status_code:0};
    },
  };
  const handlers = rpc(ctx);
  await handlers['webcast.createRoom']({title:'test'});
  const room = ctx.currentLiveRoom();
  room.startedAt = 1700000000000;
  Object.assign(state,{isStreaming:true,activeStreamId:'s'});
  const cut = async (roomId='111') => (await handlers['webcast.highlight']({roomId})).result;
  const bind = async (key,seq) => (await handlers['webcast.highlightKey']({roomId:'111',key,seq})).registered;
  return {ctx, calls, events, keys, state, room, cut, bind, handlers};
}

test('highlight needs permission, current room and two minutes of active LIVE',async () => {
  const {cut,calls,room,state} = await fixture(false);
  assert.equal(await cut(),'unavailable');
  room.allowHighlight=true;
  assert.equal(await cut('old'),'offline');
  state.isPaused=true;
  assert.equal(await cut(),'offline');
  state.isPaused=false;
  room.startedAt++;
  assert.equal(await cut(),'early');
  assert.equal(calls.length,0);
  room.startedAt--;
  assert.deepEqual(await Promise.all([cut(),cut()]),['accepted','busy']);
  assert.equal(await cut(),'busy');
  assert.equal(calls.length,1);
  const [url,options]=calls[0];
  assert.equal(url,room.host+'/webcast/game/live_fragment/cut/');
  assert.equal(options.method,'POST');
  assert.deepEqual(Object.fromEntries(new URLSearchParams(options.body)),{
    room_id:'111',end_time:'1700000120',cut_case:'1',fragment_id:'0',title:'highlight 1700000120'
  });
});

test('global shortcut changes with binding and is released on finish',async () => {
  const {keys,events,bind,handlers,calls}=await fixture();
  assert.equal(await bind('H',1),false);
  assert.equal(await bind('Ctrl+H',2),true);
  const old=keys.get('Ctrl+H');
  assert.equal(await bind('F8',3),true);
  assert.equal(await bind('Ctrl+H',2),false);
  await old();
  assert.equal(calls.length,0);
  assert.deepEqual([...keys.keys()],['F8']);
  await keys.get('F8')();
  assert.deepEqual(events,[['highlight.result',{roomId:'111',result:'accepted'}]]);
  await handlers['webcast.finishRoom']();
  assert.equal(keys.size,0);
});

test('no false success or automatic retry on errors', async () => {
  for(const result of ['rejected','unknown']){
    const {ctx,cut,calls}=await fixture();
    ctx.reply=result==='unknown'?Promise.reject(Error('timeout')):{status_code:42};
    assert.equal(await cut(),result);
    assert.equal(calls.length,1);
  }
});
