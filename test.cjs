// Frontend tests use Node during development only.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm=require('node:vm');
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
console.log('PASS: pricing, quota expiration, API fallback, session titles');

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
console.log('PASS: API fallback and live refresh during panel interaction');

const feed={}, delta=panel(feed);
const packet=(data)=>feed.message({data:{sessions:sessionList,loading:false,failed:0,...data}});
packet({version:1,rows:records});
delta("setPanelOpen(true);tab=2;page=1;render();main.scrollTop=41");
const newer=(n)=>[Date.now()+n,0,26+n,26+n,'demo',100,25,10,0,0,0,0,'',0,0,true];
packet({base:1,version:2,rows:[newer(1)],start:0,remove:0});
packet({base:2,version:3,rows:[newer(2)],start:0,remove:0});
assert.equal(delta('[rows.length,pending.items.length,main.scrollTop,page].join()'),'26,28,41,1');
packet({base:2,version:4,rows:[],start:0,remove:1});
assert.equal(messages.at(-1),'refresh');
assert.equal(delta('pending.items.length'),28);
delta('setPanelOpen(false)');
assert.equal(delta('rows.length'),28);
assert.equal(delta('rows[0].step'),28);
packet({base:3,version:4,rows:[],start:1,remove:2});
assert.equal(delta('rows.length'),26);
packet({version:5,rows:[]});
assert.equal(delta('rows.length'),0);
assert.doesNotMatch(fs.readFileSync(path.join(__dirname,'ui','index.html'),'utf8'),/<i>|<img|rel="icon"/);
console.log('PASS: consecutive deltas, frozen page, resync, deletion, no logo');
