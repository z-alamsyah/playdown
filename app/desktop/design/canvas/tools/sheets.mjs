#!/usr/bin/env node
// Review sheets: one PNG per artboard prefix, the screenshots at half size with the file name above each.
// usage: node tools/sheets.mjs   (run shot.mjs on the artboards first)
import {execFileSync} from 'node:child_process';import fs from 'node:fs';import path from 'node:path';import os from 'node:os';
const SHOTS=process.env.PD_SHOTS||'/tmp/playdown/shots';
const CH='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const PREFIXES=['Main','Sessions','Chat','Term','Files','Editor','Settings','State','X'];
const proj=new URL('../project',import.meta.url);
const names=fs.readdirSync(proj).filter(f=>f.endsWith('.dc.html')).map(f=>f.slice(0,-8)).sort();
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'pdsheet-'));
const GAP=24,LABEL=22,MAXW=3000;
for(const p of PREFIXES){
 let x=GAP,y=GAP,row=0,width=0,body='';
 for(const n of names.filter(n=>n===p||n.startsWith(p+'-'))){
  const png=path.join(SHOTS,n+'.png');if(!fs.existsSync(png)){console.log('no screenshot: '+n);continue}
  const head=fs.readFileSync(png).subarray(16,24);const w=Math.round(head.readUInt32BE(0)/2),h=Math.round(head.readUInt32BE(4)/2);
  const cw=Math.max(w,160);
  if(x>GAP&&x+cw+GAP>MAXW){x=GAP;y+=row+GAP;row=0}
  body+=`<div style="position:absolute;left:${x}px;top:${y}px"><b style="display:block;height:${LABEL}px;white-space:nowrap">${n}</b><img src="file://${png}" width="${w}" height="${h}"></div>`;
  x+=cw+GAP;width=Math.max(width,x);row=Math.max(row,h+LABEL);
 }
 if(!body)continue;
 const html=path.join(tmp,p+'.html'),out=path.join(SHOTS,'sheet-'+p+'.png');
 fs.writeFileSync(html,`<!doctype html><meta charset="utf-8"><body style="margin:0;background:#808890;color:#000;font:14px -apple-system,sans-serif">${body}</body>`);
 const a=['--headless=new','--disable-gpu','--hide-scrollbars','--allow-file-access-from-files','--no-first-run','--force-device-scale-factor=1','--user-data-dir='+path.join(tmp,'ud-'+p),`--window-size=${Math.max(width,500)},${y+row+GAP}`,'--screenshot='+out,'file://'+html];
 const run=()=>execFileSync(CH,a,{stdio:'ignore',timeout:90000});
 try{run()}catch(e){try{run()}catch(e2){console.log(p+': sheet failed '+e2.message);continue}}
 console.log(out+'  '+Math.max(width,500)+'x'+(y+row+GAP));
}
fs.rmSync(tmp,{recursive:true,force:true});
