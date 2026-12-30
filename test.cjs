// Run with Node 24+. All fixtures are synthetic.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const vm = require('node:vm');
const { execFileSync } = require('node:child_process');
const { zstdCompressSync } = require('node:zlib');
const home = fs.mkdtempSync(path.join(os.tmpdir(), 'tokenlilt-fixture-'));
try {
  const sessions = path.join(home, 'sessions');
  fs.mkdirSync(sessions);
  const timestamp = new Date().toISOString();
  const usage = { input_tokens: 100, cached_input_tokens: 25, output_tokens: 10 };
  const exact = { timestamp, type: 'token_usage_record', payload: { response_id: 'same', model: 'demo', usage } };
  const legacy = { timestamp, type: 'event_msg', payload: { type: 'token_count',
    info: { last_token_usage: usage, total_token_usage: { total_tokens: 110 } } } };
  fs.writeFileSync(path.join(sessions, 'one.jsonl'), [legacy, exact, exact].map(x=>JSON.stringify(x)).join('\n'));
  fs.writeFileSync(path.join(sessions, 'two.jsonl.zst'), zstdCompressSync(Buffer.from(JSON.stringify(legacy))));
  const result = execFileSync(process.execPath, [path.join(__dirname,'monitor.cjs'),'--test','--summary'],
    { env: { ...process.env, CODEX_HOME: home }, encoding: 'utf8' });
  assert.deepEqual(JSON.parse(result), {records:2, files:2, failed:0});
  const now = Math.floor(Date.parse(timestamp)/1000);
  const short = {window_minutes:300, used_percent:28, resets_at:now+7200};
  const week = {window_minutes:10080, used_percent:56, resets_at:now+400000};
  function quotaLine(primary,secondary,offset=0,plan_type='plus') {
    const rate_limits = {limit_id:'codex', plan_type, primary, secondary};
    return JSON.stringify({timestamp:new Date(Date.parse(timestamp)+offset*1000).toISOString(),
      type:'event_msg',payload:{type:'token_count',rate_limits}});
  }
  function snapshot(primary, secondary) {
    fs.writeFileSync(path.join(sessions,'limits.jsonl'),quotaLine(primary,secondary));
    return readQuota();
  }
  function readQuota() {
    const output = execFileSync(process.execPath,[path.join(__dirname,'monitor.cjs'),'--test'],
      {env:{...process.env,CODEX_HOME:home},encoding:'utf8'});
    return JSON.parse(output).quota;
  }
  assert.deepEqual(snapshot(short).short,[72,short.resets_at*1000]);
  assert.deepEqual(snapshot(week,short).week,[44,week.resets_at*1000]);
  const current={...week,used_percent:2,resets_at:now+500000};
  const older={...week,used_percent:71};
  const other=path.join(sessions,'other.jsonl');
  const report=(...lines)=>fs.writeFileSync(other,lines.join('\n'));
  const late=quotaLine(older,short,30);
  report(late);
  const chosen=snapshot(current);
  assert.equal(chosen.week[0],98);
  assert.equal(chosen.short,undefined);
  assert.equal(chosen.time,Date.parse(timestamp));
  report(quotaLine(current,short,5),late);
  assert.equal(snapshot(older).week[0],98);
  report(quotaLine({...current,used_percent:80,resets_at:current.resets_at-1},short,40));
  assert.equal(snapshot(current).week[0],20);
  report(quotaLine(older,short,901));
  assert.equal(snapshot(current).week[0],29);
  report(quotaLine(older,short,10,'pro'));
  assert.equal(snapshot(current).week[0],29);
  report(quotaLine({...week,resets_at:now+800000},null,5));
  assert.equal(snapshot(older).week[0],29);
  fs.unlinkSync(other);
  const api = {...exact, timestamp:new Date(Date.parse(timestamp)+1000).toISOString(),
    payload:{...exact.payload,response_id:'api'}};
  fs.writeFileSync(path.join(sessions,'api.jsonl'), JSON.stringify(api));
  assert.equal(snapshot(short,week),null);
} finally {
  fs.rmSync(home, { recursive:true, force:true });
}

const messages = [];
const sandbox = {
  localStorage: {}, document: { querySelector: () => ({}), addEventListener: () => {} }, setInterval: () => {},
  window: { chrome: { webview: { postMessage: msg => messages.push(msg), addEventListener: () => {} } } }
};
vm.createContext(sandbox);
const evaluate = code => vm.runInContext(code, sandbox);
evaluate(fs.readFileSync(path.join(__dirname,'ui','app.js'),'utf8'));
evaluate("loading=false; rows=[unpack([Date.now(),0,0,1,'demo',100,25,10,0,0,0,0,'',0,0])]; quota()");
assert.ok(messages.includes('usage:110'));
evaluate("overrides.set('demo',[2,1,5]); multiplier=2; recalculate()");
assert.equal(evaluate('rows[0].cost'), 0.00045);
evaluate('q={week:[75,Date.now()+60000]};quota()');
assert.equal(messages.at(-2),'quota:75%');
evaluate('q.short=[72,Date.now()+60000];quota()');
assert.equal(messages.at(-2),'dual:72,75');
assert.match(evaluate('quotaDetails()'),/5 小时剩余.*72%.*A44 44 0 0 1.*A44 44 0 0 0.*本周剩余.*75%/);
evaluate('q.short[0]=0;q.week[0]=100;quota()');
assert.equal(messages.at(-2),'dual:0,100');
evaluate('q.short[0]=72');
evaluate("display='tokens';quota()");
assert.equal(messages.at(-2),'usage:110');
evaluate("display='auto';q.week[1]=Date.now()-1;quota()");
assert.equal(messages.at(-2),'quota:72%');
evaluate('q.short[1]=Date.now()-1');
evaluate('q.week[1]=Date.now()-1;quota()');
assert.equal(messages.at(-2),'usage:110');
evaluate("sessions=[['https-demo-project','ff0123',0,'修改 <标题>']];selection=rows;rank=1");
assert.match(evaluate('ranking()'), /data-tip="修改 &lt;标题&gt;\nhttps-demo-project · ff0123\n/);
assert.match(evaluate('ranking()'), /class="name">修改 &lt;标题&gt;<\/span>/);
evaluate("sessions[0][3]='';");
assert.match(evaluate('ranking()'), /class="name">未命名对话<\/span>/);
console.log('PASS: JSONL, Zstd, deduplication, pricing, quota expiration, API fallback, session titles');

// Reopen in place, then simulate a cold start with the two sessions in reverse order.
const panelCode=fs.readFileSync(path.join(__dirname,'ui','app.js'),'utf8');
const storage={};
function panel(events={}){
 const main={scrollTop:0,querySelector:()=>null},nav={},footer={};
 const doc={querySelector:s=>({'#main':main,'nav':nav,'#note':footer,'#hint':{hidden:true}}[s]||null),
   activeElement:{matches:()=>false},addEventListener:()=>{}};
 const window={chrome:{webview:{...sandbox.window.chrome.webview,addEventListener:(name,fn)=>events[name]=fn}}};
 const env=vm.createContext({...sandbox,window,document:doc,localStorage:storage,requestAnimationFrame:fn=>fn()});
 vm.runInContext(panelCode,env);
 return code=>vm.runInContext(code,env);
}
const records=Array.from({length:26},(_,i)=>[Date.now()-i*100,0,i,i+1,'demo',100,25,10,0,0,0,0,'',0,0,true]);
const sessionList=[['sample','aaaaaa',0,'One','first'],['sample','aaaaaa',0,'Two','second']];
function snapshotForTest(reversed=false,loading=false){
 return 'apply('+JSON.stringify({loading,failed:0,sessions:reversed?sessionList.slice().reverse():sessionList,
  rows:loading?[]:records.map(r=>[r[0],reversed?1:0,...r.slice(2)])})+')';
}
const first=panel();
first(snapshotForTest()+";setPanelOpen(true);tab=2;range=5;session='0';filter='demo';page=1;render();main.scrollTop=73;setPanelOpen(false);setPanelOpen(true)");
assert.equal(first("[tab,page,range,session,filter,main.scrollTop].join()"),'2,1,5,0,demo,73');
const second=panel();
second(snapshotForTest(false,true)+';setPanelOpen(true);'+snapshotForTest(true));
assert.equal(second("[tab,page,range,session,filter,main.scrollTop].join()"),'2,1,5,1,demo,73');
second("tab=3;page=0;render();setPanelOpen(false)");
const third=panel();
third(snapshotForTest()+';setPanelOpen(true)');
assert.equal(third('tab'),3);
storage.panelState='{"tab":99}';
assert.equal(panel()('tab'),1);
console.log('PASS: panel reopen, cold start, filters, page, scroll and invalid state');

const events={}, live=panel(events);
function push(percent) {
 events.message({data:{loading:false,failed:0,sessions:sessionList,rows:records,
  quota:percent==null?null:{time:Date.now(),week:[percent,Date.now()+60000]}}});
}
push(29);
live('setPanelOpen(true);tab=2;page=1;render();main.scrollTop=73');
push(98);
assert.equal(messages.at(-2),'quota:98%');
assert.equal(live('[page,main.scrollTop,!!pending].join()'),'1,73,true');
live('setPanelOpen(false);setPanelOpen(true);page=0;hint.hidden=false');
push(97);
assert.equal(messages.at(-2),'quota:97%');
live("hint.hidden=true;document.activeElement.matches=()=>true");
push(96);
assert.equal(messages.at(-2),'quota:96%');
push(null);
assert.equal(messages.at(-2),'usage:2.9k');
live('setPanelOpen(false)');
assert.equal(live('q'),null);
console.log('PASS: quota overlap, reset jitter, API fallback and live refresh during panel interaction');

