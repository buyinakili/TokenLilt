// Generate a small synthetic Codex profile for --preview. Reject an existing profile.
const fs = require('node:fs'),path=require('node:path');
const root=process.argv[2];
if (!root || fs.existsSync(root)) throw new Error('Choose a new, empty fixture path.');
const dir=path.resolve(root,'sessions');
fs.mkdirSync(dir,{recursive:true});
const dark=process.argv.includes('--dark');
fs.writeFileSync(path.join(root,'config.toml'),"[desktop]\nappearanceTheme='"+(dark?'dark':'light')+"'\n");
const now=Date.now()-3000;
const titles=[];
for(let n=0;n<3;n++){
 const id='fixture-0000-0000-0000-00000001234'+n;
 const events=[];
 function add(type,payload,at=now){events.push(JSON.stringify({timestamp:new Date(at).toISOString(),type,payload}))}
 add('session_meta',{id,cwd:n===1?'C:/Demo/Client':'C:/Demo/TokenLilt'});
 titles.push(JSON.stringify({id,thread_name:['TokenLilt 插件开发','优化表格性能','核对日志解析结果'][n]}));
 for(let i=0;i<32-n*9;i++){
  const turn_id='sample-'+n+'-'+Math.floor(i/3);
  const at=now-10000-(32-i)*14000-n*166000;
  add('turn_context',{turn_id,effort:'medium',model:'gpt-6.3-astra'},at-2500);
  const input_tokens=40791+1788*i+600*n;
  add('token_usage_record',{turn_id,response_id:n+'-'+i,model:n===0?'gpt-6.3-astra':'gpt-6.2-sol',
   usage:{input_tokens,cached_input_tokens:input_tokens-789-i*3,output_tokens:400-3*i,reasoning_output_tokens:240-3*i}},at);
  if(i%3===2)add('event_msg',{type:'task_complete',turn_id,time_to_first_token_ms:1500+i*60},at+10);
 }
 const limits={limit_id:'codex',plan_type:'plus',
    primary:{window_minutes:300,used_percent:18,resets_at:Math.floor(now/1000)+14700},
    secondary:{window_minutes:10080,used_percent:63,resets_at:Math.floor(now/1000)+407000}};
 if(n===0)add('event_msg',{type:'token_count',rate_limits:limits},now-500);
 if(n===1){
  limits.secondary.resets_at-=86500;
  limits.secondary.used_percent=71;
  add('event_msg',{type:'token_count',rate_limits:limits},now);
 }
 fs.writeFileSync(path.join(dir,'rollout-'+n+'.jsonl'),events.join('\n')+'\n');
}
fs.writeFileSync(path.join(root,'session_index.jsonl'),titles.join('\n')+'\n');
