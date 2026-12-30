'use strict';
const $=s=>document.querySelector(s),send=x=>window.chrome.webview.postMessage(x);
window.onerror=(m,u,l)=>send('err:'+l+' '+m);
const main=$('#main'),hint=$('#hint'),pad=n=>String(n).padStart(2,'0'),date=t=>new Date(t),day=t=>date(t).getFullYear()+'-'+pad(date(t).getMonth()+1)+'-'+pad(date(t).getDate()),clock=t=>date(t).toTimeString().slice(0,8),stamp=t=>day(t).slice(5)+' '+clock(t),D=86400000;
const esc=x=>String(x??'').replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;').replaceAll("'",'&#39;');
const F=n=>n.toLocaleString('en-US'),K=n=>n>=1e9?(n/1e9).toFixed(2)+'B':n>=1e6?(n/1e6).toFixed(2)+'M':n>=1000?(n/1e3).toFixed(1)+'k':String(n);
const pct=(a,b)=>b?(100*a/b).toFixed(1)+'%':'—',usd=(n,k=3)=>n==null?'—':'$'+n.toFixed(n>0&&n<.001?5:k);
const C=['var(--accent)','var(--cache)','var(--output)','var(--red)','var(--green)','var(--orange)','var(--mute)'];
const defaults={'gpt-6.3-astra':[8,.4,40],'gpt-6.2-astra':[8,.4,40],'gpt-6.2-sol':[2,.1,10],'gpt-6.1-terra':[1,.05,5],'gpt-6.1-sol':[2,.1,10],'gpt-5.6-sol':[5,.5,30]};
let display = localStorage.display || 'auto';
let multiplier = Number(localStorage.multiplier) || 1;
const overrides = new Map(JSON.parse(localStorage.prices || '[]'));
function priceFor(name) {
 const price = overrides.get(name) || (Object.hasOwn(defaults, name) ? defaults[name] : null);
 return price?.map(value => value * multiplier);
}
function recalculate() {
 const reprice=x=>unpack([x.t,x.s,x.u,x.step,x.m,x.i,x.c,x.o,x.r,x.tt,x.ms,x.ft,x.effort,x.w,x.approx,x.cacheKnown]);
 rows = rows.map(reprice);
 if(pending)pending.items=pending.items.map(reprice);
 monthlyCache = null;
 quota();
}
function pricingControls() {
 const names = [...new Set([...rows.map(x=>x.m), ...overrides.keys(), ...Object.keys(defaults)])];
 return '<section><h3>计价与胶囊</h3>' +
  kv('胶囊显示', '<select id="display">'+[['auto','自动 · 可用额度'],['short','5 小时剩余'],['tokens','今日 Token'],['week','周剩余额度']].map(([id,name])=>'<option value="'+id+'" '+(display===id?'selected':'')+'>'+name+'</option>').join('')+'</select>') +
  kv('费用倍率', '<input id="multiplier" type="number" min="0.0001" step="any" value="'+multiplier+'">') +
  '<p class="copy">每百万 Token 美元单价 · 新输入 / 缓存读取 / 输出。自定义单价按固定价格估算，适用于全部历史记录。</p>'+
  '<select aria-label="计价模型" id="priceModel">'+names.map(name=>'<option>'+esc(name)+'</option>').join('')+'</select>'+
  '<div id="priceEditor" class="row"></div></section>';
}
function showPrices() {
 const name = $('#priceModel').value;
 const price = overrides.get(name) || (Object.hasOwn(defaults,name) ? defaults[name] : []);
 $('#priceEditor').innerHTML = ['新输入','缓存','输出'].map((label,index)=>
  '<input aria-label="'+label+'" required min="0" step="any" type="number" placeholder="'+label+'" value="'+(price[index]??'')+'">').join('') +
  '<button class="action" id="savePrice">保存</button><button id="resetPrice">还原</button>';
 function update(reset) {
  const inputs = [...document.querySelectorAll('#priceEditor input')];
  if (!reset && inputs.some(input=>!input.reportValidity())) return;
  if (reset) overrides.delete(name);
  else overrides.set(name,inputs.map(input=>input.valueAsNumber));
  localStorage.prices = JSON.stringify([...overrides]);
  recalculate();
  showPrices();
  $('#note').textContent = reset?'已还原默认单价':'已保存单价';
 }
 $('#savePrice').onclick=()=>update(false);
 $('#resetPrice').onclick=()=>update(true);
}
const model=m=>m.replace(/^gpt-([\d.]+)-(\w)(.*)$/,(_,v,l,n)=>'GPT-'+v+' '+l.toUpperCase()+n);
let tab=1,mode=1,range=0,rank=0,metric=0,year=new Date().getFullYear(),from=day(Date.now()-6*D),to=day(Date.now()),page=0,expanded='',filter='',session='',fx=Number(localStorage.fx)||0,open=false,loading=true,failed=0,error=false;
let q,rows=[],sessions=[],selection=[],groupRows=[],actual=0,age=0,pending=null,lastDraw=0;
const maxPage=12, ranges=['今天','1天','7天','14天','30天','全部','自定义'];
function readPanelState(){
 try {
  const state=JSON.parse(localStorage.panelState || 'null');
  if([1,2,3].includes(state?.tab))return state;
 } catch {}
 return null;
}
let resumeView=readPanelState();
if(resumeView)tab=resumeView.tab;
function savePanelState(){
 const state=resumeView ? {...resumeView,tab} : {
  tab,mode,range,rank,metric,year,page,filter,sessionKey:sessions[session]?.[4],
  scroll:main.scrollTop,...(range===6?{from,to}:{})
 };
 try{localStorage.panelState=JSON.stringify(state)}catch{}
}
function restorePanelState(state){
 const index=(n,max,fallback=0)=>Number.isSafeInteger(n)&&n>=0&&n<=max?n:fallback;
 mode=index(state.mode,2,1);
 range=index(state.range,ranges.length-1);
 rank=index(state.rank,1);
 metric=index(state.metric,3);
 if(Number.isInteger(state.year)&&state.year>=2000&&state.year<=date(Date.now()).getFullYear())year=state.year;
 if(range===6){
  const valid=v=>typeof v==='string'&&/^\d{4}-\d{2}-\d{2}$/.test(v)&&day(+date(v+'T00:00:00'))===v;
  if(valid(state.from)&&valid(state.to)&&state.from<=state.to){from=state.from;to=state.to}
  else range=0;
 }
 page=tab===2?index(state.page,rows.length):0;
 filter=state.filter&&rows.some(x=>x.m===state.filter)?state.filter:'';
}
function unpack(a){
 const [t,s,u,step,m,i,c,o,r,tt,ms,ft,effort,w,approx,cacheKnown]=a;
 const rate=priceFor(m),factor=!overrides.has(m)&&i>272000?2:1;
 const cost=rate&&!w?((i-c)*rate[0]*factor+c*rate[1]*factor+o*rate[2]*(factor===2?1.5:1))/1e6:null;
 return {t,s,u,step,m,i,c,o,r,tt,ms,ft,effort,w,approx,cacheKnown,cost,n:1,total:i+o,gen:ms?o:0,unknown:cost==null?1:0};
}
function agg(list){
 let v={t:0,i:0,c:0,o:0,r:0,n:0,ms:0,gen:0,total:0,unknown:0,cost:0,ft:0,tt:0};
 for(const x of list){v.i+=x.i;v.c+=x.c;v.o+=x.o;v.r+=x.r;v.n+=x.n;v.ms+=x.ms;v.gen+=x.gen;v.total+=x.total;v.cost+=x.cost||0;v.unknown+=x.unknown;v.t=Math.max(v.t,x.t);if(x.ft)v.ft=x.ft}
 if(v.unknown&&v.unknown===v.n)v.cost=null;
 return v
}
const bucket=(list,key)=>{let map=new Map();for(const x of list){let k=key(x);if(!map.has(k))map.set(k,[]);map.get(k).push(x)}return [...map].map(([k,a])=>({k,a,...agg(a)}))};
function span(){
 const now=Date.now(),today=+date(day(now)+'T00:00:00');
 return [[today,now],[now-D,now],[today-6*D,now],[today-13*D,now],[today-29*D,now],[Math.min(rows.at(-1)?.t||today,today),now],[+date(from+'T00:00:00'),+date(to+'T00:00:00')+D-1]][range]
}
function subset(){
 let [start,end]=span();selection=rows.filter(x=>x.t>=start&&x.t<=end);
}
function activeWindows(now = Date.now()) {
 const result = [];
 for (const [key, label] of [['short','5h'], ['week','周']]) {
  const item = q?.[key];
  if (!item || item[1] <= now) continue;
  const percent = Number(item[0].toFixed(1));
  result.push({key, label, percent, amount:percent+'%', reset:stamp(item[1])});
 }
 return result;
}
function quotaDetails() {
 if (display === 'tokens') return '';
 const limits = activeWindows();
 if (!limits.length) return '';
 if (limits.length === 2) {
  const [short, week] = limits;
  const caption = (label, limit) => '<div><span>'+label+'剩余</span><b>'+limit.amount+
   '</b><small>'+limit.reset+' 重置</small></div>';
  const half = (limit, direction, color) => {
   const path = 'M50 94 A44 44 0 0 '+direction+' 50 6';
   return '<path d="'+path+'" stroke="var(--line)"/><path d="'+path+
    '" pathLength="100" stroke-dasharray="'+limit.percent+' 100" stroke="'+color+'"/>';
  };
  return '<div class="dualQuota">'+caption('5 小时', short)+
   '<svg viewBox="0 0 100 100" aria-hidden="true" fill="none" stroke-width="8">'+
   half(short,1,'var(--accent)')+half(week,0,'var(--fg)')+
   '<path d="M50 0V10 M50 90V100" stroke="var(--soft)" stroke-width="3"/></svg>'+
   caption('本周',week)+'</div>';
 }
 return '<div class="limits">'+limits.map(limit =>
  '<div><span>'+ (limit.key==='short'?'5 小时':'本周') +'剩余</span><b>'+limit.amount+
  '</b><small>'+limit.reset+' 重置</small></div>').join('')+'</div>';
}
function quota() {
 const limits = activeWindows();
 if (!error && (display==='tokens'||(display==='auto'&&!limits.length)) && (!loading||rows.length)) {
  const midnight = new Date().setHours(0,0,0,0);
  let total = 0;
  for (const row of pending?.items || rows) {
   if (row.t < midnight) break;
   total += row.total;
  }
  send('usage:'+K(total));
  send('title:TokenLilt · 今日 '+F(total)+' Token');
  return;
 }
 const selected = display === 'auto' ? limits : limits.filter(x=>x.key===display);
 if (selected.length === 2) {
  send('dual:'+selected.map(x=>x.percent).join(','));
 } else {
  send('quota:'+(selected[0]?.amount || '—'));
 }
 const title = selected.map(x=>x.label+' '+x.amount+' '+x.reset.slice(0,-3)+' 重置').join(' / ');
 send('title:TokenLilt · '+(title || '等待 Codex 更新额度'));
}

const dot=color=>'<i class="dot" style="background:'+color+'"></i>';
const tabs=(key,labels,idx)=>'<div class="tabs">'+labels.map((l,i)=>'<button data-do="'+key+'" data-n="'+i+'" class="'+(idx===i?'on':'')+'">'+l+'</button>').join('')+'</div>';
const kv=(l,r)=>'<div class="kv"><label>'+l+'</label><aside></aside><b>'+r+'</b></div>';
function splitMetrics(v) {
 const parts = [
  ['新输入', v.i-v.c, C[0]],
  ['缓存读取', v.c, C[1]],
  ['输出', v.o, C[2]]
 ];
 let offset = 0;
 const arcs = parts.map(([,count,color]) => {
  const length = v.total ? count * 100 / v.total : 0;
  const arc = '<circle cx="64" cy="64" r="54" pathLength="100" stroke="'+color+
   '" stroke-dasharray="'+Math.max(0,length-0.65)+' 100" stroke-dashoffset="'+(-offset)+'"/>';
  offset += length;
  return arc;
 }).join('');
 const legend = parts.map(([label,count,color]) =>
  '<div>'+dot(color)+label+'<b>'+K(count)+'</b><small>'+pct(count,v.total)+'</small></div>').join('');
 const money = fx && v.cost!=null ? ' · ¥'+(v.cost*fx).toFixed(2) : '';
 return '<div class="ledger"><div class="dial"><svg viewBox="0 0 128 128" fill="none" stroke-width="10">'+
  '<circle cx="64" cy="64" r="54" stroke="var(--line)"/>'+arcs+'</svg><b>'+K(v.total)+'</b><small>Token 总量</small></div>'+
  '<div class="entries">'+legend+'</div></div><div class="sums"><div>预估费用<b>'+usd(v.cost,2)+money+'</b></div>'+
  '<div>缓存命中率<b>'+pct(v.c,v.i)+'</b></div><div>调用次数<b>'+F(v.n)+'</b></div></div>'+
  (v.unknown?'<small>* '+v.unknown+' 次缺少适用单价，金额已排除。</small>':'');
}
function period(){
 return '<div class="row">'+tabs('range',ranges,range)+'</div>'+(range===6?'<div class="wrap spaceDates" style="padding-top:8px"><input aria-label="开始日期" id="from" type="date" value="'+from+'" max="'+to+'">至<input aria-label="结束日期" id="to" type="date" value="'+to+'" min="'+from+'"></div>':'')
}
function prettyDay(t){return (date(t).getMonth()+1)+'月'+date(t).getDate()+'日'}
function trend(){
 let [a,b]=span();let width=b-a;let step=width<=D?3600000:width<=D*100?D:Math.ceil(width/(65*D))*D;
 a=step===3600000?Math.floor(a/step)*step:+date(day(a)+'T00:00:00');
 const n=Math.max(1,Math.floor((b-a)/step)+1),data=Array.from({length:n},()=>[]);
 for(const x of selection)data[Math.floor((x.t-a)/step)]?.push(x);
 let bins=data.map(agg),peak=Math.max(1,...bins.map(v=>v.total)),pos=j=>46+(j+.5)*495/n,py=v=>120-104*v.total/peak;
 let h='<section><div class="row"><h3>调用时段 <small>'+ranges[range]+'</small></h3><aside></aside><small>'+(step===3600000?'每小时 Token':step===D?'每日 Token':step/D+' 天一组')+' · 悬停查看</small></div><svg class="chart" viewBox="0 0 552 150">';
 for(let k=0;k<5;k++)h+='<path stroke="var(--line)" stroke-dasharray="3 4" d="M46 '+(120-k*26)+'H541"/><text x="0" y="'+(123-k*26)+'">'+K(Math.round(peak*k/4))+'</text>';
 const tick=new Set(Array.from({length:Math.min(n,8)},(_,i)=>Math.round((n-1)*i/Math.max(1,Math.min(n,8)-1))));
 bins.forEach((v,j)=>{const t=a+j*step;let label=step===3600000?clock(t).slice(0,5):day(t).slice(5);
 if(tick.has(j))h+='<text x="'+Math.min(531,pos(j))+'" y="142" text-anchor="middle">'+label+'</text>';
 const barWidth = Math.min(25, 495/n*0.72);
 const height = v.total ? Math.max(2,120-py(v)) : 2;
 h+='<rect x="'+(pos(j)-barWidth/2)+'" y="'+(120-height)+'" width="'+barWidth+'" height="'+height+'" rx="'+Math.min(3,barWidth/2)+'" fill="'+(v.total===peak?C[1]:v.total?C[0]:'var(--line)')+'"/>';
 h+='<rect class="area" x="'+(46+j*495/n)+'" y="0" width="'+495/n+'" height="145" data-tip="'+esc((step<D?stamp(t).slice(0,11):day(t)+(step>D?' 至 '+day(t+step-D):''))+'\n'+F(v.total)+' Token · '+v.n+' 次\n缓存命中 '+pct(v.c,v.i)+' · '+usd(v.cost))+'"/>'});
 return h+'</svg></section>'
}
const speed=v=>v.ms?(v.gen*1000/v.ms).toFixed(1):'—';
function sessionName(s){let a=sessions[s];return (a?.[0]||'会话')+' · '+(a?.[1]||s)}
function ranking(){
 const groups=bucket(selection,x=>rank?x.s:x.m);
 const value=v=>[v.total,v.cost,v.ms?v.gen*1000/v.ms:null,v.n][metric];
 groups.sort((a,b)=>(value(b)||0)-(value(a)||0));
 const max=groups.length?value(groups[0])||1:1;
 return '<section><div class="row">'+tabs('rank',['模型排行','会话排行'],rank)+'<aside></aside>'+tabs('metric',['Token','费用','均速','调用'],metric)+'</div><div class="ranks">'+(groups.slice(0,6).map((v,j)=>{
  const name=rank ? sessions[v.k]?.[3] || '未命名对话' : model(v.k);
  const heading=rank ? name+'\n'+sessionName(v.k) : name;
  return '<div class="rank" data-tip="'+esc(heading+'\n'+F(v.n)+' 次 · '+F(v.total)+' Token\n缓存命中 '+pct(v.c,v.i)+' · '+usd(v.cost))+'"><em>'+pad(j+1)+'</em><span class="name">'+esc(name)+'</span><div class="bar"><span style="width:'+(100*(value(v)||0)/max)+'%;background:'+C[j]+'"></span></div><b>'+[K(v.total),usd(v.cost,2),v.ms?'≈ '+speed(v)+' t/s':'—',F(v.n)+' 次'][metric]+'</b></div>'}).join('')||'<div class="empty">这个周期内没有调用记录</div>')+'</div></section>'
}
let monthlyCache = null;
function monthly(){
 const month = day(Date.now()).slice(0,7);
 if (!monthlyCache || monthlyCache.year!==year || monthlyCache.month!==month) {
  monthlyCache = {year, month, html: buildMonthly()};
 }
 return monthlyCache.html;
}
function buildMonthly(){
 const yrs=[...new Set(rows.map(x=>date(x.t).getFullYear()).concat(new Date().getFullYear()))];
 const data=Array.from({length:12},()=>[]),models=[...new Set(rows.map(x=>x.m))].sort();
 for(const x of rows)if(date(x.t).getFullYear()===year)data[date(x.t).getMonth()].push(x);
 const sums=data.map(agg),peak=Math.max(1,...sums.map(x=>x.total));
 let str='<section><div class="row"><h3>月度统计</h3><select id="year" aria-label="年份">'+yrs.map(y=>'<option '+(y===year?'selected':'')+'>'+y+'</option>').join('')+'</select><aside></aside><small>全年 · 悬停查看模型</small></div><svg class="chart" viewBox="0 0 552 154">';
 sums.forEach((v,j)=>{
  const x=23+j*46;let y=109,desc=year+' 年 '+(j+1)+' 月 · '+usd(v.cost,2);
  for(const g of bucket(data[j],v=>v.m).sort((a,b)=>b.total-a.total)){
   const h=g.total/peak*87;y-=h;str+='<rect x="'+(x-12)+'" y="'+y+'" width="24" height="'+h+'" fill="'+C[models.indexOf(g.k)%C.length]+'"/>';desc+='\n'+model(g.k)+'  '+K(g.total)+' · '+usd(g.cost,2)
  }
  str+='<g text-anchor="middle">'+(v.n?'<text x="'+x+'" y="'+(y-6)+'">'+usd(v.cost,0)+'</text><text x="'+x+'" y="148">'+K(v.total).replace(/(\.\d)\d([MB])$/,'$1$2')+'</text>':'<circle cx="'+x+'" cy="107" r="1.5" fill="var(--mute)"/>')+'<text class="'+(j===new Date().getMonth()&&year===new Date().getFullYear()?'active':'')+'" x="'+x+'" y="128">'+(j+1)+'月</text></g><rect class="area" data-tip="'+esc(desc)+'" width="46" height="150" x="'+(x-23)+'" y="0"/>';
 });
 return str+'</svg><div class="legend">'+models.filter(m=>data.some(a=>a.some(x=>x.m===m))).map(m=>'<span>'+dot(C[models.indexOf(m)%C.length])+esc(model(m))+'</span>').join('')+'</div></section>'
}
function stats(){
 const [a,b]=span(),v=agg(selection);
 return '<section><div class="row"><b>'+prettyDay(a)+(day(a)===day(b)?'':' – '+prettyDay(b))+'</b><aside></aside>'+period().replace('<div class="wrap spaceDates"','</div><div class="wrap spaceDates"')+(range===6?'':'</div>')+'<div id="limitSummary"></div>'+splitMetrics(v)+'</section>'+trend()+ranking()+monthly();
}

function elapsedSince(timestamp, now = Date.now()) {
 const seconds = Math.max(0, Math.floor((now - timestamp) / 1000));
 if (seconds < 60) return seconds + ' 秒';
 const minutes = Math.floor(seconds / 60);
 if (minutes < 60) return minutes + ' 分钟';
 const hours = Math.floor(minutes / 60);
 if (hours < 24) return hours + ' 小时' + (minutes % 60 ? ' ' + minutes % 60 + ' 分钟' : '');
 return Math.floor(hours / 24) + ' 天' + (hours % 24 ? ' ' + hours % 24 + ' 小时' : '');
}
function lastCallLabel(timestamp) {
 return '距上次调用 ' + elapsedSince(timestamp);
}
function cacheHistory() {
 const last = session ? rows.find(row => String(row.s) === session) : rows[0];
 if (!last) return '';
 const title = sessions[last.s]?.[3] || sessionName(last.s);
 const when = day(last.t) + ' ' + clock(last.t);
 const details = [title, when + ' · ' + model(last.m),
  last.cacheKnown === false ? '未报告缓存用量' : '缓存读取 ' + F(last.c) + ' / 输入 ' + F(last.i) + ' Token',
  '最近一次记录，下一次是否命中以实际返回为准'].join('\n');
 return '<div class="cacheHistory" data-tip="' + esc(details) + '">' +
  '<time data-last="' + last.t + '">' + lastCallLabel(last.t) + '</time><span>' + esc(title) + ' · ' +
  esc(model(last.m)) + '</span><b>上次命中率 ' + (last.cacheKnown === false ? '—' : pct(last.c,last.i)) + '</b></div>';
}


function callsData(){
 actual=selection.filter(x=>(!filter||x.m===filter)&&(!session||session===String(x.s)));
 if(mode===1)return actual;
 if(!mode)return bucket(actual,x=>x.u).map(g=>({...g,m:[...new Set(g.a.map(x=>x.m))].join(' / '),s:g.a[0].s,tt:g.ft,step:g.k+1}));
 return bucket(actual,x=>x.m).map((g,i)=>({...g,m:g.k,step:i+1}))
}
function callTable(){
 groupRows=callsData();
 const pages=Math.max(1,Math.ceil(groupRows.length/maxPage));page=Math.min(page,pages-1);
 const options=(a,selected,label)=>'<option value="">'+label+'</option>'+a.map(([id,l])=>'<option value="'+esc(id)+'" '+(String(id)===selected?'selected':'')+'>'+esc(l)+'</option>').join('');
 let s='<section class="callBox"><div class="row">'+tabs('mode',['按轮','按步查看 ('+F(actual.length)+')','总汇总'],mode)+'<aside></aside><select id="model" aria-label="筛选模型">'+options([...new Set(rows.map(x=>x.m))].map(m=>[m,model(m)]),filter,'全部模型')+'</select></div><div class="tools">'+period()+'<aside></aside><select id="session" aria-label="筛选会话">'+options([...new Set(rows.map(x=>x.s))].map(k=>[k,(sessions[k]?.[3] ? sessions[k][3]+' · ' : '')+sessionName(k)]),session,'全部会话')+'</select></div>';
 if(range===6)s=s.replace('class="tools"','class="tools wrap"');
 s+=cacheHistory();
 const latestBySession = new Map();
 for (const row of rows) {
  if (!latestBySession.has(row.s)) latestBySession.set(row.s,row.t);
 }
 if(mode===2)s+=splitMetrics(agg(actual));
 s+='<table><colgroup><col style="width:9%"><col style="width:25%"><col style="width:10%"><col style="width:9%"><col style="width:24%"><col style="width:11%"><col style="width:12%"></colgroup><thead><tr><th>'+['轮次','步序','调用'][mode]+'</th><th>模型</th><th data-tip="输出 Token ÷ 首个流事件至响应结束的时间。仅统计有匹配时间的调用。">≈ 速度</th><th data-tip="按步为请求至首个流事件的估计时间；按轮优先采用 Codex 记录的首字耗时。">'+(mode===1?'≈ ':'')+'首字</th><th>输入 / 推理 / 其他</th><th>缓存</th><th>费用</th></tr></thead><tbody>';
 for(const [index,x] of groupRows.slice(page*maxPage,(page+1)*maxPage).entries()){
  let ratio=x.i?x.c/x.i:1,key=mode+'_'+x.step+'_'+x.t,chosen=expanded===key;
  let m=model(x.m)+(x.effort?' · '+x.effort:'');
  let detail=mode===1?'会话内第 '+x.step+' 步':mode===0?'第 '+x.step+' 轮 · '+x.n+' 次':'共 '+x.n+' 次';
  let rowLabel=mode===2?F(x.n):'#'+x.step;
  const sid = mode === 2 ? (session ? Number(session) : null) : x.s;
  const conversation = sid === null ? '' : (sessions[sid]?.[3] || '未命名对话')+'\n';
  const lastCall = latestBySession.get(sid);
  let tip=conversation+stamp(x.t)+'  '+detail+'\n'+m+'\n输入 '+F(x.i)+'（缓存 '+F(x.c)+'） · 输出 '+F(x.o)+'\n'+(x.ms?'估算速度 '+speed(x)+' tok/s · ':'')+'估算费用 '+usd(x.cost,5);
  s+='<tr class="data '+(chosen?'chosen':ratio<.25?'low':'')+'" data-do="detail" data-key="'+key+'" data-last="'+(lastCall||'')+'" data-tip="'+esc(tip)+'"><td>'+rowLabel+'</td><td>'+esc(m)+'</td><td>'+speed(x)+'</td><td class="'+(x.tt>5000?'warn':'')+'">'+(x.tt?(x.tt/1000).toFixed(1)+'s':'—')+'</td><td>'+[x.i,x.r,x.o-x.r].map(K).join(' / ')+'</td><td class="'+(ratio>=.9?'good':ratio<.5?'bad':'warn')+'">'+pct(x.c,x.i)+'</td><td class="'+(ratio<.25?'bad':'')+'">'+usd(x.cost)+'</td></tr>';
  if(chosen){
   const rate=priceFor(x.m),mul=!overrides.has(x.m)&&x.i>272000?2:1;
   s+='<tr><td colspan="7" class="more">'+esc(stamp(x.t)+' · '+detail+' · '+(mode!==2?sessionName(x.s)+' · ':'')+m)+'<br>输入 '+F(x.i)+'　新输入 '+F(x.i-x.c)+'　命中 '+F(x.c)+'　输出 '+F(x.o)+'（推理 '+F(x.r)+'）<br>'+(mode===1&&rate&&x.cost!=null?'新输入 '+usd((x.i-x.c)*rate[0]*mul/1e6,5)+' ＋ 缓存 '+usd(x.c*rate[1]*mul/1e6,5)+' ＋ 输出 '+usd(x.o*rate[2]*(mul===2?1.5:1)/1e6,5)+'　':'')+'预估 '+usd(x.cost,5)+(x.approx?' · 旧版日志用量事件':'')+(x.unknown?' · 无单价部分未计费':'')+'</td></tr>'
  }
 }
 return s+'</tbody></table>'+(!groupRows.length?'<div class="empty">此范围暂无匹配记录</div>':'')+'<div class="pager"><small>速度单位 tok/s · 点击行展开 · — 无数据</small><aside></aside><button data-do="first" '+(!page?'disabled':'')+'>最新</button><button data-do="back" '+(!page?'disabled':'')+'>上一页</button>'+(page+1)+' / '+pages+'<button data-do="next" '+(page+1>=pages?'disabled':'')+'>下一页</button></div></section>'
}
function settings(){
 return pricingControls()+'<section><h3>显示与数据</h3>'+kv('额度更新时间','<span id="quotaTime">'+(age?stamp(age):'等待用量记录')+'</span>')+kv('日志范围','本机活动及归档会话 · 约 3 秒检查一次')+kv('日志读取异常',failed+' 个文件')+'<div class="kv"><label for="fx">人民币参考汇率（每美元）</label><aside></aside><input type="number" id="fx" min="0" max="100" step=".01" placeholder="不折算" value="'+(fx||'')+'"></div></section><section><h3>统计口径</h3><div class="copy">额度来自本机 Codex 日志。同套餐的周额度记录在 15 分钟内交错时，优先采用重置时间较晚的周期。切换账号后请核对更新时间和重置时间。拖动圆环可移动，点击外部、再次点击圆环或按 Esc 收起。<br><br>步序按会话独立计数。缓存命中率按缓存输入占全部输入的比例计算。输出已含推理，其他输出包含正文和工具调用。<br><br>逐步首字与速度根据本机请求、首个流事件及响应结束时间估算。缺少匹配时显示 —。按轮首字使用已完成轮次的记录，均速仅计可匹配的输出和时长。<br><br>按内置参考价或自定义单价与倍率折算美元，未含工具、加速等费用，不代表订阅扣款。内置价格输入超过 272k 时按长上下文估算。无适用价格时显示 —。</div></section><section><h3>本机隐私</h3><p class="copy">仅读取本机用量和计时记录，不上传数据。统计限于本机可见的会话。项目名用于区分会话。</p><div class="space"></div><div class="row"><button data-do="refresh" class="action">重新读取</button><aside></aside><button data-do="exit" class="bad">退出悬浮窗</button></div></section>'
}
function render(reset=false){
 if(!open && !lastDraw)return;
 const resume=resumeView&&!loading&&!error;
 const prev=resume&&Number.isFinite(resumeView.scroll)?resumeView.scroll:reset?0:main.scrollTop;
 subset();
 const nav=['用量概览','调用明细','偏好设置'];
 $('nav').innerHTML=nav.map((l,i)=>'<button class="'+(i+1===tab?'on':'')+'" data-do="tab" data-n="'+(i+1)+'">'+l+'</button>').join('');
 main.innerHTML=error?'<section>读取失败。<button data-do="refresh">重新读取</button></section>':!rows.length&&loading?'<section>正在读取本地会话…</section>':[null,stats,callTable,settings][tab]();
 if ($('#priceModel')) showPrices();
 if(tab===1)refreshLimits();
 main.scrollTop=prev;lastDraw=Date.now();
 if(resume)resumeView=null;
 $('#note').textContent=failed?failed+' 份日志未读取':loading?'正在补全历史数据…':tab===2?'已选 '+F(actual.length)+' 次 · '+usd(agg(actual).cost,3):tab===3?'本机数据':'共 '+F(selection.length)+' 次调用';
}
function updateQuota(snapshot){
 q=snapshot;
 age=q?.time||0;
 quota();
 const time=$('#quotaTime');
 if(time)time.textContent=age?stamp(age):'等待用量记录';
 if(open&&tab===1)refreshLimits();
}
let receivedVersion=0;
function receive(p){
 if (p.error) {pending=null;receivedVersion=0;apply(p);return}
 const before=pending?.items||rows;
 const delta=p.base!=null;
 if(delta&&(receivedVersion!==p.base||p.start<0||p.remove<0||p.start+p.remove>before.length)){
  send('refresh');
  return;
 }
 const changed=p.rows.map(unpack);
 const items=delta?before.slice(0,p.start).concat(changed,before.slice(p.start+p.remove)):changed;
 receivedVersion=p.version||0;
 const next={items,sessions:p.sessions,quota:p.quota,loading:p.loading,failed:p.failed};
 if(!error&&open&&!loading&&(document.activeElement.matches('input,select')||!hint.hidden||expanded||page>0)){
  // Freeze only the visible table while reading or editing. Patches build on the
  // newest pending data, including any new calls that arrived on the same page.
  pending=next;
  updateQuota(next.quota);
 } else {
  pending=null;
  apply(next);
 }
 if(!p.loading && p.version)send('applied:'+p.version);
}
function apply(p){
 if(p.error){error=true;quota();render();return}
 const key=resumeView?.sessionKey || sessions[session]?.[4];
 const needsRender=loading||error||!open;
 monthlyCache = null;
 error=false;loading=p.loading;failed=p.failed;sessions=p.sessions;rows=p.items||p.rows.map(unpack);updateQuota(p.quota);
 if(!loading && resumeView)restorePanelState(resumeView);
 const sid=key?sessions.findIndex(s=>s[4]===key):-1;
 session=sid<0?'':String(sid);
 if(tab!==3||needsRender)render();
}
function processPending(){if(pending){const p=pending;pending=null;apply(p)}}
function refreshLimits(){
 const summary = $('#limitSummary');
 if(!summary)return;
 const html = quotaDetails();
 if(summary.renderedLimits!==html){
  summary.innerHTML=html;
  summary.renderedLimits=html;
 }
}
function setPanelOpen(visible){
 // Keep the current view laid out while the native window is hidden.
 open=visible;
 hint.hidden=true;
 hoveredTip=null;
 if(!visible)savePanelState();
 if(pending)processPending();
 else if(!lastDraw)render();
 if(!visible)return;
 refreshLimits();
 if(tab===2){
  const time=main.querySelector('time[data-last]');
  if(time)time.textContent=lastCallLabel(Number(time.dataset.last));
 }
 const now=Date.now();
 if(tab!==3 && (range===1 || day(lastDraw)!==day(now) || date(lastDraw).getHours()!==date(now).getHours())){
  requestAnimationFrame(()=>{if(open && tab!==3 && lastDraw<now)render()});
 }
}
window.chrome.webview.addEventListener('message',e=>{
 const p=e.data;
 if(typeof p==='string'){
  if(p.startsWith('theme:')){
   const [mode,background,foreground,accent]=p.slice(6).split(',');
   const root=document.documentElement;
   root.dataset.mode=mode;
   root.style.setProperty('--bg',background);
   root.style.setProperty('--fg',foreground);
   root.style.setProperty('--accent',accent);
   return;
  }
  if(p==='prepare'){
   if(!open && !loading && !error){
    monthly();
    refreshLimits();
   }
   return;
  }
  if(p==='error'){pending=null;error=true;quota();render();return}
  setPanelOpen(p==='open');
 }else receive(p)
});
function refresh(){processPending();send('refresh');$('#note').textContent='刷新中…';setTimeout(()=>{quota();render()},800)}
document.onclick=e=>{
 const b=e.target.closest('[data-do]');if(!b)return;let key=b.dataset.do,n=Number(b.dataset.n);hint.hidden=true;
 if(key==='exit'){savePanelState();return send('exit')}if(key==='refresh')return refresh();
 let reset=false;
 if(key==='detail'){expanded=expanded===b.dataset.key?'':b.dataset.key;render();return}
 if(key==='rank')rank=n;
 else if(key==='metric')metric=n;
 else if(key==='year')year=n;
 else if(key==='next')page++;
 else if(key==='back')page=Math.max(page-1,0);
 else {reset=true;page=0;
  if(key==='tab'){tab=n;resumeView=null;if(tab===2){filter='';session=''}}
  if(key==='range')range=n;
  if(key==='mode')mode=n;
 }
 expanded='';if(!page)processPending();render(reset);savePanelState();
};
main.onchange=e=>{
 const v=e.target.value;
 if (e.target.closest('#priceEditor')) return;
 if (e.target.id==='priceModel') return showPrices();
 if (e.target.id==='display') {localStorage.display=display=v; quota();return}
 if (e.target.id==='multiplier') {
  if (!v || !e.target.reportValidity()) {e.target.value=multiplier;return}
  localStorage.multiplier=multiplier=Number(v);
  recalculate();
  return;
 }
 switch(e.target.id){case 'from':if(v&&v<=to)from=v;break;case 'to':if(v&&v>=from)to=v;break;case 'model':filter=v;break;case 'session':session=v;break;case 'year':year=+v;break;case 'fx':fx=+v>0&&+v<=100?+v:0;localStorage.fx=fx;break}
 page=0;expanded='';processPending();render();savePanelState()
};
let hoveredTip;
function updateHint() {
 const {tip, last} = hoveredTip.dataset;
 if (!last) {hint.textContent=tip;return}
 const lines = tip.split('\n');
 lines.splice(1,0,lastCallLabel(Number(last)));
 hint.textContent=lines.join('\n');
}
setInterval(()=>{
 if(!open || tab!==2) return;
 const time = main.querySelector('time[data-last]');
 if(time) time.textContent = lastCallLabel(Number(time.dataset.last));
 if(!hint.hidden && hoveredTip?.dataset.last) updateHint();
},1000);
main.onmousemove=e=>{
 hoveredTip=e.target.closest('[data-tip]');
 hint.hidden=!hoveredTip;
 if(!hoveredTip)return;
 updateHint();
 hint.style.left=Math.max(5,Math.min(e.clientX+10,innerWidth-hint.offsetWidth-10))+'px';
 hint.style.top=(e.clientY+hint.offsetHeight+20<innerHeight?e.clientY+13:Math.max(6,e.clientY-hint.offsetHeight-10))+'px';
};
main.onmouseleave=()=>{hint.hidden=true};
let saveScroll;
main.onscroll=()=>{
 hint.hidden=true;
 clearTimeout(saveScroll);
 if(open&&!loading&&!error)saveScroll=setTimeout(savePanelState,150);
};
document.onkeydown=e=>{if(e.key==='Escape')send('close')};
document.oncontextmenu=e=>{e.preventDefault();send('menu')};
document.addEventListener('focusin',e=>{if(e.target.matches('select,input[type=date]'))send('choosing')});
document.addEventListener('focusout',()=>send('done'));
document.addEventListener('change',()=>send('done'));
setInterval(()=>{
 quota();
 if(!open)return;
 refreshLimits();
 if(!document.activeElement.matches('input,select')&&hint.hidden&&!page&&!expanded)processPending();
},3000);
window.checkView=view=>{const idx={stats:0,monthly:0,calls:1,settings:2}[view];document.querySelectorAll('nav button')[idx].click();if(view==='monthly')main.scrollTop=main.scrollHeight};
window.checkAll=()=>{
 let result={count:rows.length,quota:q,fail:failed,mode:[],fields:[],over:[]};
 for(tab=1;tab<4;tab++)for(range=0;range<7;range++)for(mode=0;mode<3;mode++){
  render(true);if(main.scrollWidth>main.clientWidth+2)result.over.push([tab,range,mode]);if(tab===2&&range===0)result.mode.push(groupRows.length)
 }
 range=0;tab=2;mode=1;render();$('.data')?.click();result.detail=!!$('.more');result.clips=Array.from(main.querySelectorAll('tr.data td, th')).filter(el=>el.scrollWidth>el.clientWidth+1).map(e=>e.innerText).slice(0,12);result.fields=Array.from(main.querySelectorAll('td')).slice(0,7).map(e=>e.innerText);
 $('.data')?.click();const old=page;$('[data-do="next"]')?.click();result.pager=page>old;$('[data-do="first"]')?.click();
 const ss=$('#session');ss.selectedIndex=1;ss.dispatchEvent(new Event('change',{bubbles:true}));result.session=actual.length>0&&actual.every(x=>String(x.s)===session);
 $('[data-do="range"][data-n="5"]').click();result.all=selection.length===rows.length;
 $('[data-do="tab"][data-n="1"]').click();$('[data-do="rank"][data-n="1"]').click();result.ranks=rank===1&&!!$('.rank');
 return result
};
quota();send('ready');


