#!/usr/bin/env node
// Render artboards in headless Chrome with the local shim, save a PNG, print lint findings.
// usage: node shot.mjs Name [Name2 ...] [--state '{"k":1}'] [--click '["#id"]'] [--out suffix] [--nolint] [--scale 1]
import {execFileSync} from 'node:child_process';import fs from 'node:fs';import path from 'node:path';import os from 'node:os';import {fileURLToPath} from 'node:url';
const here=path.dirname(fileURLToPath(import.meta.url));const proj=path.join(here,'..','project');
const SHOTS=process.env.PD_SHOTS||'/tmp/playdown/shots';
fs.mkdirSync(SHOTS,{recursive:true});
const args=process.argv.slice(2);const names=[];const opt={};
for(let i=0;i<args.length;i++){if(args[i].startsWith('--')){const k=args[i].slice(2);if(k==='nolint')opt[k]=1;else opt[k]=args[++i]}else names.push(args[i].replace(/\.dc\.html$/,''))}
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'pdshot-'));const site=path.join(tmp,'site');fs.mkdirSync(site);
for(const f of fs.readdirSync(proj)){if(f.endsWith('.dc.html')||f.endsWith('.css'))fs.copyFileSync(path.join(proj,f),path.join(site,f))}
fs.copyFileSync(path.join(here,'support.js'),path.join(site,'support.js'));
const CH='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
// run Chrome, retrying once when it times out
function chrome(a,o){try{return execFileSync(CH,a,o)}catch(e){if(e.code!=='ETIMEDOUT')throw e;return execFileSync(CH,a,o)}}
let fail=0;
for(const n of names){const file=path.join(site,n+'.dc.html');if(!fs.existsSync(file)){console.log(n+': MISSING');fail=1;continue}
 const src=fs.readFileSync(file,'utf8');const m=/"\$preview"\s*:\s*\{\s*"width"\s*:\s*(\d+)\s*,\s*"height"\s*:\s*(\d+)/.exec(src);
 const W=+(opt.w||(m&&m[1])||1440),H=+(opt.h||(m&&m[2])||900);
 if(/\[\[[a-z][a-z0-9-]*(:\d+)?\]\]/.test(src))console.log(n+': has unexpanded [[icon]] tokens, run expand.py');
 const q=new URLSearchParams();if(opt.state)q.set('state',opt.state);if(opt.click)q.set('click',opt.click);
 const base='file://'+file;const png=path.join(SHOTS,n+(opt.out?'-'+opt.out:'')+'.png');
 const common=['--headless=new','--disable-gpu','--hide-scrollbars','--allow-file-access-from-files','--no-first-run','--force-device-scale-factor='+(opt.scale||1),'--user-data-dir='+path.join(tmp,'ud-'+n),`--window-size=${W},${H}`,'--virtual-time-budget=1500'];
 try{chrome([...common,'--screenshot='+png,base+(q.toString()?'?'+q:'')],{stdio:'ignore',timeout:60000})}catch(e){console.log(n+': screenshot failed '+e.message);fail=1;continue}
 let rep='';
 if(!opt.nolint){q.set('lint','1');try{const dom=chrome([...common,'--dump-dom',base+'?'+q],{encoding:'utf8',timeout:60000,maxBuffer:64*1024*1024,stdio:['ignore','pipe','ignore']});
   const mm=/<pre id="__lint">([\s\S]*?)<\/pre>/.exec(dom);if(mm){const j=JSON.parse(mm[1].replace(/&quot;/g,'"').replace(/&lt;/g,'<').replace(/&gt;/g,'>').replace(/&amp;/g,'&'));
    const sz=j.size.map(Math.round);rep=(sz[0]!==W||sz[1]!==H?`  ROOT SIZE ${sz[0]}x${sz[1]} (frame ${W}x${H})\n`:'')+j.issues.map(s=>'  '+s).join('\n')}else rep='  (no lint output: script error?)'}catch(e){rep='  lint failed '+e.message}}
 console.log(`${n}: ${W}x${H} -> ${png}`+(rep?'\n'+rep:'  clean'))}
fs.rmSync(tmp,{recursive:true,force:true});process.exit(fail);
