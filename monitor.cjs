'use strict';
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {createHash}=require('node:crypto');
const {createZstdDecompress}=require('node:zlib'),{createInterface}=require('node:readline');
const home=process.env.CODEX_HOME||path.join(os.homedir(),'.codex');
const files=new Map(), timings=new Map(), isTest=process.argv.includes('--test');
let cursor=0,db,dbFile='',scan=0,prevError=0;
// Use the same display names as Codex. Never derive titles from prompts.
let titles = new Map();
let indexVersion = '';
function refreshTitles() {
  const file = path.join(home, 'session_index.jsonl');
  try {
    const stat = fs.statSync(file);
    const version = stat.size + ':' + stat.mtimeMs;
    if (version === indexVersion) return false;
    const next = new Map();
    for (const line of fs.readFileSync(file, 'utf8').split('\n')) {
      if (!line.trim()) continue;
      try {
        const entry = JSON.parse(line);
        if (typeof entry.id === 'string' && typeof entry.thread_name === 'string') {
          next.set(entry.id, entry.thread_name.replace(/\s+/g, ' ').trim().slice(0, 180));
        }
      } catch { /* Ignore partial or malformed index entries. */ }
    }
    titles = next;
    indexVersion = version;
    return true;
  } catch (error) {
    if (error.code !== 'ENOENT' || !indexVersion) return false;
    titles.clear();
    indexVersion = '';
    return true;
  }
}
function walk(dir,out){
  if(!fs.existsSync(dir))return;
  for(const f of fs.readdirSync(dir,{withFileTypes:true})){
    const file=path.join(dir,f.name);
    if(f.isDirectory()&&f.name!=='.tmp')walk(file,out);
    if(f.isFile()&&/\.jsonl(\.zst)?$/.test(f.name))out.set(file,fs.statSync(file));
  }
}
// Concurrent conversations can report the prior cycle for a few minutes.
// Logs carry no account ID. Compare whole snapshots only within a short overlap.
const overlapMs=15*60*1000, resetJitterMs=60*1000;
function getQuota(p,t){
  if(!p||p.limit_id&&p.limit_id!=='codex')return;
  const q={time:t};
  for(const w of [p.primary,p.secondary]){
    if(!w||!Number.isFinite(w.used_percent))continue;
    const key=w.window_minutes===10080?'week':w.window_minutes===300?'short':'';
    const reset=w.resets_at*1000;
    if(key&&Number.isFinite(w.resets_at)&&reset>t&&reset<=t+w.window_minutes*60000+resetJitterMs)
      q[key]=[Math.min(100,Math.max(0,100-w.used_percent)),reset];
  }
  if(q.week||q.short)return q;
}
function rememberQuota(f,q,plan){
  f.quotas??=new Map();
  const reset=(q.week||q.short)[1];
  const kind=(plan||'')+(q.week?':week':':short');
  const key=kind+':'+reset;
  if(!f.quotas.has(key)||q.time>=f.quotas.get(key).q.time)f.quotas.set(key,{kind,reset,q});
  f.lastQuota=Math.max(f.lastQuota||0,q.time);
  for(const [id,x] of f.quotas)if(x.q.time<f.lastQuota-overlapMs)f.quotas.delete(id);
}
function selectQuota(candidates){
  const latest=candidates.reduce((a,b)=>!a||b.q.time>a.q.time?b:a,null);
  if(!latest)return null;
  const recent=candidates.filter(x=>x.kind===latest.kind && x.q.time>=latest.q.time-overlapMs && x.reset>latest.q.time);
  const newestReset=recent.reduce((max,x)=>Math.max(max,x.reset),0);
  // Allow rounding differences in resets_at. Usage may legitimately decrease.
  return recent.filter(x=>x.reset>=newestReset-resetJitterMs)
    .reduce((q,x)=>!q||x.q.time>q.time?x.q:q,null);
}
function ingest(f,line){
 if(!line.includes('"token_usage_record"')&&!line.includes('"token_count"')&&!line.includes('"session_meta"')&&!line.includes('"turn_context"')&&!line.includes('"task_complete"')&&!line.includes('"task_started"'))return;
 let e;try{e=JSON.parse(line)}catch{return}
 const p=e.payload||{},t=Date.parse(e.timestamp);
 if(e.type==='session_meta'){f.id=p.id||f.id; f.project=path.win32.basename(p.cwd||'')||'未命名';return}
 if(e.type==='turn_context'){f.turn=p.turn_id;f.model=p.model;f.effort=p.effort;return}
 if(e.type==='event_msg'&&p.type==='task_started'){f.turn=p.turn_id;return}
 if(e.type==='event_msg'&&p.type==='task_complete'){if(p.turn_id&&p.time_to_first_token_ms>=0)f.first.set(p.turn_id,p.time_to_first_token_ms);return}
 if(!Number.isFinite(t))return;
 const exact=e.type==='token_usage_record';
 if(!exact){
   if(e.type!=='event_msg'||p.type!=='token_count')return;
   const q=getQuota(p.rate_limits,t); if(q)rememberQuota(f,q,p.rate_limits.plan_type);
   if(p.info?.model_context_window)f.ctx=p.info.model_context_window;
   const total=p.info?.total_token_usage?.total_tokens;
   if(f.exact||!total||total===f.total)return;
   f.total=total;
 }
 const u=exact?p.usage:p.info?.last_token_usage;
 if(!u||(!u.input_tokens&&!u.output_tokens))return;
 if(exact&&!f.exact){f.rows.length=0;f.exact=true}
 const i=u.input_tokens||0,c=Math.min(i,u.cached_input_tokens||0),o=u.output_tokens||0,r=Math.min(o,u.reasoning_output_tokens||0);
 const turn=p.turn_id||f.turn||String(t);
 f.rows.push({t,turn,id:p.response_id||[f.id,turn,exact?t:f.total].join(':'),model:p.model||f.model||'未知',effort:f.effort||'',i,c,o,r,w:u.cache_write_input_tokens||0,cacheKnown:Number.isFinite(u.cached_input_tokens)});
}
async function read(file,s){
 const z=file.endsWith('.zst');let f=files.get(file);
 if(f&&f.mtime===s.mtimeMs&&f.pos===s.size)return;
 if(!f||z||s.size<=f.pos||f.birth!==s.birthtimeMs)f={id:path.basename(file).slice(-42),rows:[],first:new Map(),pos:0,birth:s.birthtimeMs};
 if(s.size>f.pos){
  const raw=fs.createReadStream(file,{start:f.pos,end:s.size-1,highWaterMark:256*1024});
  const input=z?raw.pipe(createZstdDecompress()):raw;
  if(z)raw.on('error',e=>input.destroy(e));
  try{
    if(z){
      for await(const line of createInterface({input,crlfDelay:Infinity}))ingest(f,line);
      f.pos=s.size;
    }else{
      let left=Buffer.alloc(0);
      for await(const b of input){
        const data=left.length?Buffer.concat([left,b]):b;
        let a=0,k;while((k=data.indexOf(10,a))!==-1){
          ingest(f,data.toString('utf8',a,k));a=k+1;
        }
        f.pos+=a;left=Buffer.from(data.subarray(a));
      }
      if(left.length&&left.at(-1)===125){ingest(f,left.toString('utf8'));f.pos+=left.length}
    }
  }finally{raw.destroy()}
 }
 // Session array positions change between scans. Keep a stable, opaque filter key.
 f.viewKey ??= createHash('sha256').update(path.basename(file).replace(/\.zst$/,'')).digest('hex').slice(0,24);
 f.mtime=s.mtimeMs;files.set(file,f);
}
// Estimate the interval from request log to first stream item. Never use tool duration as generation time.
function pollTimings(){
 try{
  if(!db){
   const name=fs.readdirSync(home).filter(n=>/^logs_\d+\.sqlite$/.test(n)).sort().pop();if(!name)return;
   dbFile=path.join(home,name);db=new (require('node:sqlite').DatabaseSync)(dbFile,{readOnly:true,timeout:80});
   db.exec('pragma query_only=on; pragma busy_timeout=80;');
  }
  const last=db.prepare('select max(id) as n from logs').get().n;
  if(!last||last===cursor)return;
  if(last<cursor){cursor=0;timings.clear()}
  const sql="select ts*1000 + ts_nanos/1000000.0 t, thread_id id, target='feedback_tags' req, substr(feedback_log_body,instr(feedback_log_body,'turn.id=')+8,42) turn from logs where id>? and id<=? and thread_id is not null and ((target='feedback_tags' and instr(feedback_log_body,'transport=')>0) or (target='codex_core::stream_events_utils' and instr(feedback_log_body,'item_type=')>0)) order by id";
  for(const row of db.prepare(sql).iterate(Math.max(cursor,last-90000),last)){
   if(!timings.has(row.id))timings.set(row.id,[]);
   const ar=timings.get(row.id);
   if(row.req){ar.push([row.t,0,row.turn.match(/[0-9a-f-]{36}/i)?.[0]]);if(ar.length>3500)ar.shift()}
   else if(ar.length&&!ar.at(-1)[1])ar.at(-1)[1]=row.t;
  }
  cursor=last;
 }catch{}
}
function measure(group){
 const a=timings.get(group.id);if(!a)return;
 let j=0,prev=0;
 for(const x of group.rows){
  while(j+1<a.length&&a[j+1][0]<=x.t)j++;
  const [start,first,turn]=a[j];
  if(start>prev&&(!turn||x.turn===turn)&&start<first&&first<x.t-80&&x.t-start<240000){
    x.ms=Math.round(first-start);x.gen=Math.round(x.t-first)
  }
  prev=x.t;
 }
}
function pack(loading,failed){
 pollTimings();
 const quotaSessions = new Set();
 const all=[],seen=new Set(),sessions=[],turns=new Map(),candidates=[];
 for(const f of files.values()){
  if(f.quotas)for(const item of f.quotas.values())candidates.push(item);
  if(!f.rows.length)continue;
  measure(f);const sid=sessions.length;sessions.push([f.project||'未命名',f.id.slice(-6),f.ctx||0,titles.get(f.id)||"",f.viewKey]);
  if (f.quotas) quotaSessions.add(sessions[sid]);
  let step=0;
  for(const x of f.rows){
    step++;if(seen.has(x.id))continue;seen.add(x.id);
    if(!turns.has(x.turn))turns.set(x.turn,turns.size);
    all.push([x.t,sid,turns.get(x.turn),step,x.model,x.i,x.c,x.o,x.r,x.ms||0,x.gen||0,f.first.get(x.turn)||0,x.effort,x.w,!f.exact?1:0,x.cacheKnown]);
  }
 }
 all.sort((a,b)=>b[0]-a[0]);
 let quota=selectQuota(candidates);
 // A newer session without a quota snapshot may be an API-only conversation.
 if (all.length && quota && all[0][0] > quota.time) {
  const latest = sessions[all[0][1]];
  if (!quotaSessions.has(latest)) quota = null;
 }
 const payload={rows:all,sessions,quota,loading,failed};
 if(isTest && process.argv.includes("--summary")){
   if(!loading)console.log(JSON.stringify({records:all.length,files:files.size,failed}));
   return;
 }
 if(isTest){
   if(!loading)console.log(JSON.stringify({n:all.length,files:files.size,timed:all.filter(x=>x[10]).length,turns:turns.size,quota,models:[...new Set(all.map(r=>r[4]))],estimated:all.filter(x=>x[14]).length,failed,latest:all.slice(0,2)}));
 }else process.stdout.write(JSON.stringify(payload)+'\n');
}
async function update(){
 const list=new Map();for(const k of ['sessions','archived_sessions'])walk(path.join(home,k),list);
 for(const file of list.keys())if(file.endsWith('.zst')&&list.has(file.slice(0,-4)))list.delete(file);
 let changed=refreshTitles(),errors=0;
 for(const file of files.keys())if(!list.has(file)){files.delete(file);changed=true}
 const pending=[...list].filter(([name,s])=>files.get(name)?.mtime!==s.mtimeMs||files.get(name)?.pos!==s.size).sort((a,b)=>b[1].mtimeMs-a[1].mtimeMs);
 for(const [name,s] of pending){
   try{await read(name,s);changed=true;if(!scan&&files.size===1)pack(true,0)}catch{errors++;files.delete(name)}
 }
 if(!scan||changed||errors!==prevError||scan%30===0)pack(false,errors);
 prevError=errors;scan++;
}
async function cycle(){
 try{await update()}catch(e){if(isTest)throw e;process.stdout.write('{"error":true}\n')}
 if(!isTest)setTimeout(cycle,3000);
}
if(!isTest){process.stdin.resume();process.stdin.on('data',()=>{scan=0});process.stdin.on('end',()=>process.exit());process.stdout.on('error',()=>process.exit())}
cycle();

