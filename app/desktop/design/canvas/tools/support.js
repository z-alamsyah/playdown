/* LOCAL PREVIEW SHIM ONLY. Not part of the canvas and never published.
   A small stand-in for the canvas runtime so artboards can be rendered and linted in headless Chrome. */
(function(){
class DCLogic{constructor(p){this.props=p||{};if(!this.state)this.state={}}
 setState(s){Object.assign(this.state,typeof s==='function'?s(this.state):s);if(this.__re)this.__re()}
 forceUpdate(){if(this.__re)this.__re()} renderVals(){return{}}}
function load(url){const x=new XMLHttpRequest();x.open('GET',url,false);x.send();return x.responseText}
function parse(html){const d=new DOMParser().parseFromString(html,'text/html');const x=d.querySelector('x-dc');const sc=d.querySelector('script[data-dc-script]');
 let hel='';x.querySelectorAll('helmet').forEach(h=>{hel+=h.innerHTML;h.remove()});
 let props={};try{props=JSON.parse(sc.getAttribute('data-props')||'{}')}catch(e){document.title='BAD data-props '+e}
 return{tpl:x,code:sc?sc.textContent:'class Component extends DCLogic{}',hel,props}}
function mk(code){return new Function('DCLogic',code+';return Component')(DCLogic)}
function look(path,sc){path=path.trim();if(path==='true')return true;if(path==='false')return false;if(path==='null')return null;
 if(/^-?\d+(\.\d+)?$/.test(path))return +path;if(/^(['"]).*\1$/.test(path))return path.slice(1,-1);
 let v=sc;for(const k of path.split('.')){if(v==null)return undefined;v=v[k]}return v}
const WHOLE=/^\s*\{\{\s*([^}]+?)\s*\}\}\s*$/, ANY=/\{\{\s*([^}]+?)\s*\}\}/g;
function interp(s,sc){return s.replace(ANY,(m,p)=>{const v=look(p,sc);return v==null?'':String(v)})}
function camel(s){return s.replace(/-([a-z])/g,(m,c)=>c.toUpperCase())}
function proc(node,sc,out){
 if(node.nodeType===3){out.appendChild(document.createTextNode(interp(node.nodeValue,sc)));return}
 if(node.nodeType!==1)return;
 const tag=node.tagName.toLowerCase();
 if(tag==='sc-if'){const m=WHOLE.exec(node.getAttribute('value')||'');const v=m?look(m[1],sc):node.getAttribute('value');if(v)node.childNodes.forEach(c=>proc(c,sc,out));return}
 if(tag==='sc-for'){const m=WHOLE.exec(node.getAttribute('list')||'');const list=(m?look(m[1],sc):[])||[];const as=node.getAttribute('as')||'item';
  list.forEach((it,i)=>{const s2=Object.assign(Object.create(sc),{[as]:it,$index:i});node.childNodes.forEach(c=>proc(c,s2,out))});return}
 if(tag==='dc-import'){const name=node.getAttribute('name');const props={};
  for(const a of node.attributes){if(a.name==='name'||a.name.startsWith('hint-'))continue;const m=WHOLE.exec(a.value);props[camel(a.name)]=m?look(m[1],sc):interp(a.value,sc)}
  const holder=document.createElement('div');holder.style.display='contents';holder.setAttribute('data-import',name);out.appendChild(holder);mount(name+'.dc.html',props,holder,false);return}
 const el=document.createElementNS(node.namespaceURI,node.tagName.toLowerCase()===node.tagName?node.tagName:node.localName);
 for(const a of node.attributes){const m=WHOLE.exec(a.value);
  if(m){const v=look(m[1],sc);
   if(/^on[A-Z]/.test(a.name)||/^on[a-z]+$/.test(a.name)&&typeof v==='function'){if(typeof v==='function')el.addEventListener(a.name.slice(2).toLowerCase(),v);continue}
   if(v===false||v==null)continue;el.setAttribute(a.name,v===true?'':String(v))}
  else el.setAttribute(a.name,interp(a.value,sc))}
 if(el.hasAttribute('defaultvalue')){const dv=el.getAttribute('defaultvalue');el.removeAttribute('defaultvalue');if(el.localName==='textarea')el.textContent=dv;else el.setAttribute('value',dv)}
 node.childNodes.forEach(c=>proc(c,sc,el));out.appendChild(el)}
function mount(url,props,host,top){const p=parse(load(url));if(p.hel){const st=document.createElement('div');st.innerHTML=p.hel;[...st.children].forEach(c=>document.head.appendChild(c))}
 const C=mk(p.code);const inst=new C(props);inst.props=props;if(!inst.state)inst.state={};
 if(top){const q=new URLSearchParams(location.search).get('state');if(q)Object.assign(inst.state,JSON.parse(q));window.__dc=inst}
 const render=()=>{const frag=document.createDocumentFragment();const vals=inst.renderVals()||{};p.tpl.childNodes.forEach(c=>proc(c,vals,frag));host.replaceChildren(frag)};
 inst.__re=render;render();if(inst.componentDidMount)inst.componentDidMount();return p}
/* ---- lint ---- */
function rgba(s){const m=/rgba?\(([^)]+)\)/.exec(s);if(!m)return[0,0,0,0];const a=m[1].split(/[ ,/]+/).map(Number);return[a[0],a[1],a[2],a.length>3?a[3]:1]}
function over(f,b){const a=f[3]+b[3]*(1-f[3]);if(a===0)return[0,0,0,0];return[(f[0]*f[3]+b[0]*b[3]*(1-f[3]))/a,(f[1]*f[3]+b[1]*b[3]*(1-f[3]))/a,(f[2]*f[3]+b[2]*b[3]*(1-f[3]))/a,a]}
function lum(c){const f=v=>{v/=255;return v<=.03928?v/12.92:Math.pow((v+.055)/1.055,2.4)};return .2126*f(c[0])+.7152*f(c[1])+.0722*f(c[2])}
function bgOf(el){let layers=[];for(let e=el;e&&e.nodeType===1;e=e.parentElement){const cs=getComputedStyle(e);const c=rgba(cs.backgroundColor);if(c[3]>0)layers.push(c);if(cs.backgroundImage!=='none'&&c[3]===0)layers.push([128,128,128,0]);if(c[3]>=1)break}
 let acc=[255,255,255,1];for(let i=layers.length-1;i>=0;i--)acc=over(layers[i],acc);return acc}
function lint(root){const out=[];const rr=root.getBoundingClientRect();const seen=new Set();
 const w=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);let n;
 while(n=w.nextNode()){const t=n.nodeValue.trim();if(!t)continue;const el=n.parentElement;if(!el||el.closest('script,style'))continue;
  if(/\{\{|\}\}|\[\[[a-z]/.test(t))out.push('HOLE  "'+t.slice(0,60)+'"');
  const cs=getComputedStyle(el);if(cs.visibility==='hidden'||cs.display==='none')continue;
  const rg=document.createRange();rg.selectNodeContents(n);const r=rg.getBoundingClientRect();if(r.width===0||r.height===0)continue;
  const key=t.slice(0,40)+'|'+Math.round(r.left)+'|'+Math.round(r.top);
  // clipping against the nearest clipping ancestor and the artboard
  const cut=el.closest('[data-cut],.ell');
  if(!cut&&(r.right>rr.right+1||r.bottom>rr.bottom+1||r.left<rr.left-1||r.top<rr.top-1))out.push('OUTSIDE-ARTBOARD  "'+t.slice(0,50)+'" at '+Math.round(r.left)+','+Math.round(r.top));
  for(let e=el;!cut&&e&&e!==root.parentElement;e=e.parentElement){const s=getComputedStyle(e);if(s.overflow!=='visible'||s.overflowX!=='visible'){
    const b=e.getBoundingClientRect();
    if(r.right>b.right+1.5||r.bottom>b.bottom+1.5||r.left<b.left-1.5||r.top<b.top-1.5){out.push('CLIPPED  "'+t.slice(0,50)+'" by <'+e.tagName.toLowerCase()+' class="'+e.className+'"> ('+Math.round(r.right-b.right)+'px right, '+Math.round(r.bottom-b.bottom)+'px bottom)');break}}}
  // contrast
  if(el.closest('[data-nolint],.dis,[disabled],[aria-disabled="true"]'))continue;
  const fg=rgba(cs.color);const bg=bgOf(el);let op=1;for(let e=el;e&&e.nodeType===1;e=e.parentElement)op*=parseFloat(getComputedStyle(e).opacity);
  const f=over([fg[0],fg[1],fg[2],fg[3]*op],bg);const L1=lum(f),L2=lum(bg);const ratio=(Math.max(L1,L2)+.05)/(Math.min(L1,L2)+.05);
  const px=parseFloat(cs.fontSize);const big=px>=24||(px>=18.66&&parseInt(cs.fontWeight)>=700);
  if(ratio<(big?3:4.5)&&!seen.has(key)){seen.add(key);out.push('CONTRAST '+ratio.toFixed(2)+'  "'+t.slice(0,50)+'" '+cs.color+' on rgb('+bg.slice(0,3).map(Math.round)+') '+px+'px')}}
 // sibling overlap of text boxes is not checked here: look at the screenshot.
 return out}
document.addEventListener('DOMContentLoaded',()=>{
 const st=document.createElement('style');st.textContent='x-dc,sc-if,sc-for,dc-import,helmet{display:contents}html,body{margin:0}';document.head.appendChild(st);
 const x=document.querySelector('x-dc');const host=document.createElement('div');host.id='__root';host.style.display='contents';x.parentNode.insertBefore(host,x);
 const p=mount(location.pathname.split('/').pop(),{},host,true);x.remove();
 const q=new URLSearchParams(location.search);
 const fin=()=>{if(q.get('lint')){const root=host.firstElementChild||host;const rep=lint(root);const pre=document.createElement('pre');pre.id='__lint';pre.textContent=JSON.stringify({size:[root.getBoundingClientRect().width,root.getBoundingClientRect().height],issues:rep});document.body.appendChild(pre)}};
 if(q.get('click')){const sels=JSON.parse(q.get('click'));sels.forEach(s=>{const e=document.querySelector(s);if(e)e.click();else console.log('no '+s)})}
 setTimeout(fin,50)});
})();
