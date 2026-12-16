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
  const short = {window_minutes:300, used_percent:28, resets_at:2000000000};
  const week = {window_minutes:10080, used_percent:56, resets_at:2000100000};
  function snapshot(primary, secondary) {
    const rate_limits = {limit_id:'codex', plan_type:'plus', primary, secondary};
    const event = {timestamp, type:'event_msg', payload:{type:'token_count', rate_limits}};
    fs.writeFileSync(path.join(sessions,'limits.jsonl'), JSON.stringify(event));
    const output = execFileSync(process.execPath,[path.join(__dirname,'monitor.cjs'),'--test'],
      {env:{...process.env,CODEX_HOME:home},encoding:'utf8'});
    return JSON.parse(output).quota;
  }
  assert.deepEqual(snapshot(short).short,[72,2000000000000]);
  assert.deepEqual(snapshot(week,short).week,[44,2000100000000]);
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
assert.equal(messages.at(-2),'limits:5h 72%');
evaluate('q.short[1]=Date.now()-1');
evaluate('q.week[1]=Date.now()-1;quota()');
assert.equal(messages.at(-2),'usage:110');
evaluate("sessions=[['https-demo-project','ff0123',0,'修改 <标题>']];selection=rows;rank=1");
assert.match(evaluate('ranking()'), /data-tip="修改 &lt;标题&gt;\nhttps-demo-project · ff0123\n/);
assert.match(evaluate('ranking()'), /class="name">修改 &lt;标题&gt;<\/span>/);
evaluate("sessions[0][3]='';");
assert.match(evaluate('ranking()'), /class="name">未命名对话<\/span>/);
console.log('PASS: JSONL, Zstd, deduplication, pricing, quota expiration, API fallback, session titles');

