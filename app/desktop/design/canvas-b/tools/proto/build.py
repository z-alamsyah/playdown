#!/usr/bin/env python3
# Builds project/O2-Proto.dc.html, the clickable prototype, from the approved Option B boards.
# usage: python3 tools/proto/build.py
import re,json,html,os,sys
H=os.path.dirname(os.path.abspath(__file__)); P=os.path.join(H,'..','..','project'); sys.path.insert(0,H)
from files import F
B={n:open(f'{P}/O2-{n}.dc.html').read() for n in 'Main Files Sessions Computers Devices Settings SetApp SetAccounts SetAgent Search Window Menus ChatTools Dialogs'.split()}
SVG=r'<svg(?:(?!</svg>).)*</svg>'
def bal(s,i):                      # the balanced element that starts at i
    t=re.match(r'<([a-z]+)',s[i:]).group(1); d=0
    for m in re.finditer(r'<(/?)%s\b[^>]*>'%t,s[i:]):
        d+=-1 if m.group(1) else 1
        if d==0: return s[i:i+m.end()]
    raise ValueError(t)
def el(b,mark,after=0):
    s=B[b]; i=s.index(mark,after); return bal(s,i)
def ic(b,after,n=0,end=1200):     # nth svg after a marker
    i=B[b].index(after); return re.findall(SVG,B[b][i:],re.S)[n]
def before(b,mark):                # last svg before a marker
    i=B[b].index(mark); return re.findall(SVG,B[b][:i],re.S)[-1]
def IF(v,x): return f'<sc-if value="{{{{{v}}}}}" hint-placeholder-val="{{{{false}}}}">{x}</sc-if>'
def FOR(l,a,x): return f'<sc-for list="{{{{{l}}}}}" as="{a}" hint-placeholder-count="1">{x}</sc-for>'
def rep(s,a,b,n=1):
    assert s.count(a)==n,(s.count(a),a[:90]); return s.replace(a,b)
M=B['Main']
# icons
tree={n:re.findall(SVG,x,re.S) for x,n in re.findall(r'<button class="tr [^"]*" style="--d:\d">(.*?)<span>([^<]*)</span></button>',M,re.S)}
CR,CD=tree['.claude'][0],tree['docs'][0]
FI={'ts':tree['client.ts'][0],'md':tree['plan.md'][0],'html':tree['index.html'][0],'json':tree['package.json'][0],'yaml':tree['pnpm-lock.yaml'][0],'env':tree['.env.example'][0],'git':tree['.gitignore'][0]}
DI={'grey':tree['.claude'][1],'blue':tree['docs'][1],'yellow':tree['public'][1],'green':tree['src'][1],'purple':tree['components'][1],'red':tree['tests'][1]}
def fic(p): return ''.join(IF(f'{p}i_{k}',v) for k,v in FI.items())
def dic(p): return ''.join(IF(f'{p}d_{k}',v) for k,v in DI.items())
G_ASK=before('Main','<button class="tl">Wave 2 build'); G_WORK=before('Main','<button class="tl">Fix paging'); G_DONE=before('Main','<span class="nm ell">Seed data')
G_IDLE=before('Main','<button class="tl">zsh')
def gl(p): return IF(p+'s_ask',G_ASK)+IF(p+'s_work',G_WORK)+IF(p+'s_done',G_DONE)
X=ic('Main','aria-label="Close tab"'); FOLD=ic('Main','<span class="nm ell">Rewrite intro')
D=B['Devices']
def dicon(n): return ic('Devices','__') if 0 else re.findall(SVG,B['Computers'][:B['Computers'].index(f'<span class="nm">{n}')],re.S)[-1]
K={'laptop':dicon('MacBook'),'desktop':dicon('Mac mini'),'phone':dicon('Dina’s iPhone'),'tablet':dicon('Work tablet'),'globe':dicon('Office PC')}
kic=lambda p,big=False:''.join(IF(f'{p}k_{k}',v.replace('width="17" height="17"','width="26" height="26"') if big else v) for k,v in K.items())
i=B['Computers'].index('Mac mini</span>'); G_ON=re.findall(SVG,B['Computers'][i:],re.S)[0]; i=B['Computers'].index('Studio</span>'); G_OFF=re.findall(SVG,B['Computers'][i:],re.S)[0]; i=B['Computers'].index('Work tablet</span>'); G_AGO=re.findall(SVG,B['Computers'][i:],re.S)[0]
OPN=ic('Computers','title="Open in new window"')
# ---- frame
mb=el('Main','<div class="mb"')
for n in 'File Edit View Session Terminal Go Window Help'.split(): mb=rep(mb,f'<span>{n}</span>',f'<button onClick="{{{{o_{n}}}}}" style="{{{{c_{n}}}}}">{n}</button>')
mb=rep(mb,'<b>Playdown</b>','<button onClick="{{o_Playdown}}" style="{{c_Playdown}}"><b>Playdown</b></button>')
menus='';x0={'Playdown':34,'File':108,'Edit':148,'View':189,'Session':236,'Terminal':300,'Go':368,'Window':402,'Help':464}
for n,x in x0.items():
    i=B['Menus'].index(f'<div class="cap2">{n}</div><div class="menu">'); m=bal(B['Menus'],B['Menus'].index('<div class="menu">',i))
    menus+=IF('m_'+n,rep(m,'<div class="menu">',f'<div class="menu mbm" style="left:{x}px;top:24px;min-width:220px">'))
tb=el('Main','<header class="tb">')
tb=rep(tb,'<button class="place"','<button class="place" onClick="{{openPlace}}"')
tb=rep(tb,'<button class="on" aria-current="page">Work</button>','<button class="{{cWork}}" onClick="{{goWork}}">Work</button>')
m=re.search(r'<button>Sessions<span class="cnt">('+SVG+r')2</span></button><button>Devices</button>',tb,re.S)
tb=rep(tb,m.group(0),'<button class="{{cSess}}" onClick="{{goSess}}">Sessions'+IF('hasAsk','<span class="cnt">'+m.group(1)+'{{nAsk}}</span>')+'</button><button class="{{cDev}}" onClick="{{goDev}}">Devices</button>')
tb=rep(tb,'<button class="find">','<button class="find" onClick="{{openPal}}">')
# ---- left column
lc=el('Main','<aside class="lc" aria-label="Files">')
i=lc.index('<div class="tree">'); lc=lc[:i]
lc=rep(lc,'<button class="on">Files</button><button>Search</button>','<button class="{{cFiles}}" onClick="{{toFiles}}">Files</button><button class="{{cSearch}}" onClick="{{toSearch}}">Search</button>')
i=lc.index('<div class="lh">'); lh=lc[i:]; lc=lc[:i]
lh=rep(lh,'<input placeholder="Filter files"','<input placeholder="Filter files" value="{{ff}}" onInput="{{onFf}}"')
lh=rep(lh,'aria-label="New file">','aria-label="New file" onClick="{{addFile}}">'); lh=rep(lh,'aria-label="New folder">','aria-label="New folder" onClick="{{addFolder}}">')
row='<button class="{{r.c}}" style="--d:{{r.d}}" onClick="{{r.go}}">'+IF('r.shut',CR)+IF('r.open',CD)+IF('r.dir',dic('r.'))+IF('r.file',fic('r.'))+'<span>{{r.name}}</span></button>'
tre='<div class="tree" style="overflow-y:auto">'+IF('adding','<label class="fld foc" style="margin:4px 8px"><input autofocus="true" placeholder="{{addPh}}" aria-label="{{addPh}}" value="{{addText}}" onInput="{{onAdd}}" onKeyDown="{{addKey}}"></label>')+FOR('rows','r',row)+IF('noRows','<div class="empty2">No files match.</div>')+'</div>'
s=B['Search']; i=s.index('6 matches in 3 files'); rf0=bal(s,s.index('<div class="rf">',i)); rs=re.findall(SVG,rf0,re.S)
sinp=re.findall(SVG,s[s.index('<div class="sbox">'):],re.S)[0]
srch='<div class="sbox"><label class="fld">'+sinp+'<input placeholder="Search in files" aria-label="Search in files" value="{{sq}}" onInput="{{onSq}}"></label></div>'+IF('hasFound','<div class="note2" style="border:0;padding:0 12px 4px">{{foundText}}</div>')+'<div style="overflow-y:auto;min-height:0">'+FOR('found','f','<div class="rf">'+rs[0]+fic('f.')+'<b>{{f.name}}</b><small>{{f.path}}</small><span class="sp"></span><small>{{f.n}}</small></div>'+FOR('f.hits','h','<button class="hl" onClick="{{h.go}}"><i>{{h.n}}</i><span>{{h.a}}<span class="hit">{{h.b}}</span>{{h.z}}</span></button>'))+'</div>'+IF('noFound','<div class="empty2">No results.</div>')
lc=IF('showL',lc+IF('lFiles',lh+tre)+IF('lSearch',srch)+'</aside>')
# ---- chat pane
cp=el('Main','<section class="pane foc" aria-label="Chat: Wave 2 build">')
i=cp.index('<div class="ts">'); ts=bal(cp,i); tail=ts[ts.index('<span class="sp">'):]
tail=rep(tail,'<button class="tsb w">','<button class="tsb w" onClick="{{openNew}}">')
tabs=FOR('ctabs','t','<div class="{{t.c}}">'+gl('t.')+'<button class="tl" onClick="{{t.go}}">{{t.name}}</button>'+IF('t.cur','<button class="x" aria-label="Close tab" onClick="{{t.close}}">'+X+'</button>')+'</div>')
cts='<div class="ts">'+tabs+tail
ft=bal(cp,cp.index('<div class="ft">'))
ft=rep(ft,'<button class="on">Chat</button><button>Terminal</button>','<button class="{{cChat}}" onClick="{{toChat}}">Chat</button><button class="{{cTerm}}" onClick="{{toTerm}}">Terminal</button>')
h=re.search(r'<button class="tool">('+SVG+')History',ft,re.S).group(1); d=re.search(r'<button class="tool">('+SVG+')Details',ft,re.S).group(1)
ft=rep(ft,f'<button class="tool">{h}History',f'<button class="tool" onClick="{{{{goSess}}}}">{h}History'); ft=rep(ft,f'<button class="tool">{d}Details',f'<button class="{{{{cDetails}}}}" onClick="{{{{fDetails}}}}">{d}Details')
lst=bal(cp,cp.index('<div class="c-list split">')); inner=lst[len('<div class="c-list split">'):-6]
perm=bal(inner,inner.index('<div class="c-card perm">')); before_perm=inner.replace(perm,'')
def permcard(p):
    p=rep(p,'<button class="c-btn fill">','<button class="c-btn fill" onClick="{{yes}}">'); p=re.sub(r'<button class="c-btn">Yes, and','<button class="c-btn" onClick="{{always}}">Yes, and',p); return rep(p,'<button class="c-btn danger">','<button class="c-btn danger" onClick="{{no}}">')
intro=permcard(perm).replace('Allow Bash?','Allow Edit?').replace('$ pnpm test --filter paging','docs/intro.md  +12 −3').replace('Bash(pnpm test:*)','edits in docs')
fx=B['Files']; j=fx.index('aria-label="Chat: Fix paging"'); fl=bal(fx,fx.index('<div class="c-list split">',j)); flin=fl[len('<div class="c-list split">'):-6]
toolrow=re.search(r'<div class="c-tool"><button class="c-tool-h">.*?</button></div>',inner,re.S).group(0)
toolrow=re.sub(r'<b>Edit</b><span class="d">.*?</span><span class="t">.*?</span>','<b>{{m.tool}}</b><span class="d">{{m.d}}</span><span class="t">{{m.t}}</span>',toolrow)
msgs=FOR('msgs','m',IF('m.isMe','<div class="c-bubble">{{m.me}}</div>')+IF('m.isTool',toolrow)+IF('m.isMd','<div class="c-md"><p>{{m.md}}</p></div>'))
lst='<div class="c-list split" data-list="1" style="overflow-y:auto">'+IF('isWave',before_perm+IF('permAsk',permcard(perm)))+IF('isFix',flin)+msgs+IF('introAsk',intro)+IF('noMsgs','<div class="c-md"><p>Write a message to start.</p></div>')+'</div>'
sa=re.findall(SVG,cp[cp.index('<div class="c-status on">'):],re.S)[0]; sw=re.findall(SVG,fx[fx.index('<div class="c-status on">',j):],re.S)[0]
stat=IF('stAsk',f'<div class="c-status on">{sa}<span>Waiting for your answer</span></div>')+IF('stWork',f'<div class="c-status on">{sw}<span>Working…</span></div>')
comp=bal(cp,cp.index('<div class="c-composer">')); stopb=re.findall(r'<button class="c-cb send" aria-label="Stop">.*?</button>',fx,re.S)[0]; sendb=re.findall(r'<button class="c-cb send" aria-label="Send">.*?</button>',comp,re.S)[0]
comp=rep(comp,'<textarea class="c-input" rows="1"','<textarea class="c-input" rows="1" value="{{draft}}" onInput="{{onDraft}}" onKeyDown="{{draftKey}}"')
comp=rep(comp,sendb,IF('stWork',stopb.replace('<button','<button onClick="{{stop}}"'))+IF('stAsk',sendb.replace('<button','<button onClick="{{send}}"'))+IF('stDone',sendb.replace('<button','<button onClick="{{send}}"')))
comp=rep(comp,'<button class="c-model">Opus 5.5 · High','<button class="c-model" onClick="{{nextModel}}">{{model}}'); comp=rep(comp,'aria-label="Permission mode"','aria-label="Permission mode" title="{{mode}}" onClick="{{nextMode}}"')
chat=IF('hasChat','<section class="{{chatPane}}" aria-label="Chat" onMouseDown="{{focChat}}">'+cts+ft+IF('asChat','<div class="chat">'+lst+stat+comp+'</div>')+IF('asTerm','<pre class="term" style="background:var(--terminal-bg);overflow:hidden"><span class="p">web-app</span> $ claude --resume\n\n<span class="h">✻</span> Claude Code\n  {{model}}\n  ~/code/web-app\n\n&gt; {{curName}}\n\n  <span class="q">This is the same session as in Chat.</span>\n\n&gt; <span class="cur"></span></pre>')+'</section>')
# ---- file pane
fp=el('Main','<section class="pane" aria-label="File: paging.ts">')
ftab=FOR('ftabs','t','<div class="{{t.c}}">'+fic('t.')+'<button class="tl" onClick="{{t.go}}">{{t.name}}</button>'+IF('t.ud','<i class="ud" title="Unsaved"></i>')+IF('t.cur','<button class="x" aria-label="Close tab" onClick="{{t.close}}">'+X+'</button>')+'</div>')
tsv=re.findall(r'<button class="tool">('+SVG+')(Annotate|Find|Outline)',fp,re.S); TI={n:v for v,n in tsv}
crumb=bal(fx,fx.index('<div class="crumb">')); csep=re.findall(SVG,crumb,re.S)[0]
fft='<div class="ft">'+IF('isMd','<div class="seg s"><button class="{{cEdit}}" onClick="{{toEdit}}">Edit</button><button class="{{cPrev}}" onClick="{{toPrev}}">Preview</button></div>')+IF('showCode','<div class="crumb">'+FOR('crumbs','c','<span>{{c.t}}</span>'+csep)+''.join(IF('fi_'+k,v) for k,v in FI.items())+'<b>{{fname}}</b></div>')+'<span class="sp"></span>'+''.join(f'<button class="{{{{{c}}}}}" onClick="{{{{{f}}}}}">{TI[n]}{n}</button>' for n,c,f in (('Annotate','cAnnot','fAnnot'),('Find','cFind','fFind'),('Outline','cOutline','fOutline')))+'</div>'
fb=bal(fx,fx.index('<div class="fb">'))
fb=rep(fb,'<input value="cursor" aria-label="Find">','<input value="{{fq}}" onInput="{{onFq}}" aria-label="Find">'); fb=rep(fb,'2 of 7','{{fcount}}'); fb=rep(fb,'aria-label="Previous match">','aria-label="Previous match" onClick="{{fPrev}}">'); fb=rep(fb,'aria-label="Next match">','aria-label="Next match" onClick="{{fNext}}">'); fb=rep(fb,'aria-label="Close find">','aria-label="Close find" onClick="{{fFind}}">')
code='<div class="code" style="overflow:auto">'+FOR('code','l','<div class="{{l.c}}"><i>{{l.n}}</i><u></u><span>'+FOR('l.segs','g','<span class="{{g.c}}">{{g.t}}</span>')+'</span></div>')+'</div>'
T=lambda k:'<span class="{{b.an}}" >{{b.t}}</span>'+IF('b.has','<span class="anm">{{b.num}}</span>')
doc='<article class="doc" style="overflow-y:auto">'+FOR('blocks','b',IF('b.h1','<h1 style="{{b.st}}" onClick="{{b.pick}}">'+T(0)+'</h1>')+IF('b.h2','<h2 style="{{b.st}}" onClick="{{b.pick}}">'+T(0)+'</h2>')+IF('b.p','<p style="{{b.st}}" onClick="{{b.pick}}">'+T(0)+'</p>')+IF('b.li','<ul style="margin-bottom:2px"><li style="{{b.st}}" onClick="{{b.pick}}">'+T(0)+'</li></ul>'))+'</article>'
np=bal(fx,fx.index('<aside class="np"')); snd=re.search(r'<button class="btn pri">('+SVG+')Send to',np,re.S).group(1)
npn='<aside class="np" aria-label="Notes"><div class="sh">Notes</div>'+IF('noNotes','<div class="empty2">Click a sentence to add a note.</div>')+FOR('notes','n','<div class="nt"><span class="anm">{{n.num}}</span><span class="q ell">{{n.q}}</span><label class="fld" style="grid-column:2;margin-top:5px"><input data-note="1" placeholder="Your note" aria-label="Your note" value="{{n.t}}" onInput="{{n.on}}"></label></div>')+IF('hasNotes','<div class="foot"><button class="btn pri" onClick="{{sendNotes}}">'+snd+'<span class="ell">{{sendTo}}</span></button></div>')+'</aside>'
oln='<nav class="ol" aria-label="Outline"><div class="sh">Outline</div>'+FOR('ol','o','<button data-w="1"><span class="kd">{{o.kd}}</span><span class="ell">{{o.t}}</span></button>')+IF('noOl','<div class="empty2">Nothing to list.</div>')+'</nav>'
filep=IF('hasFile','<section class="{{filePane}}" aria-label="File" onMouseDown="{{focFile}}"><div class="ts">'+ftab+tail+fft+IF('find',fb)+'<div class="hsp">'+IF('showCode',code)+IF('preview',doc)+IF('editing','<textarea aria-label="Markdown" spellcheck="false" style="flex:1;min-width:0;padding:12px 18px;border:0;outline:0;resize:none;background:var(--bg);color:var(--text);font:12.5px/20px var(--mono)" value="{{text}}" onInput="{{onText}}"></textarea>')+IF('notesOn',npn)+IF('outline',oln)+'</div></section>')
empty=IF('nothing','<section class="pane" style="align-items:center;justify-content:center;gap:10px"><span class="aux">Nothing is open</span><button class="btn pri" onClick="{{openNew}}">New agent</button></section>')
# ---- dock
dk=el('Main','<section class="dock"'); dts=bal(dk,dk.index('<div class="ts">')); dt=dts[dts.index('<span class="sp">'):]
dt=rep(dt,'<button class="tsb w">','<button class="tsb w" onClick="{{newTerm}}">'); dt=rep(dt,'<button class="on">Bottom</button><button>Right</button>','<button class="{{cBot}}" onClick="{{toBot}}">Bottom</button><button class="{{cRight}}" onClick="{{toRight}}">Right</button>'); dt=rep(dt,'aria-label="Hide dock">','aria-label="Hide dock" onClick="{{fD}}">')
pre=bal(dk,dk.index('<pre class="term">'))
dock=IF('showD','<section class="{{dockCls}}" aria-label="Terminal dock" style="{{dockStyle}}"><div class="ts">'+FOR('terms','t','<div class="{{t.c}}">'+IF('t.run',G_WORK)+IF('t.idle',G_IDLE)+'<button class="tl" onClick="{{t.go}}">{{t.name}}</button>'+IF('t.cur','<button class="x" aria-label="End terminal" onClick="{{t.close}}">'+X+'</button>')+'</div>')+dt+IF('isDev',pre)+IF('isSh','<div class="term" style="overflow:hidden">'+FOR('tout','o',IF('o.isC','<div><span class="p">web-app</span> $ {{o.c}}</div>')+IF('o.isT','<div>{{o.t}}</div>'))+'<div style="display:flex"><span><span class="p">web-app</span> $&nbsp;</span><input data-tin="1" aria-label="Terminal input" spellcheck="false" style="flex:1;border:0;outline:0;padding:0;background:none;color:inherit;font:inherit" value="{{tin}}" onInput="{{onTin}}" onKeyDown="{{tinKey}}"></div></div>')+'</section>')
# ---- activity and details
rc=el('Main','<aside class="rc" aria-label="Activity">'); secs=[]; i=0
while (i:=rc.find('<section class="blk">',i))>=0: b=bal(rc,i); secs.append(b); i+=len(b)
sess1='<div class="ss {{x.cls}}"><button class="hd" onClick="{{x.open}}">'+gl('x.')+'<span class="nm ell">{{x.name}}</span><span class="tm">{{x.tm}}</span><span class="pl">'+FOLD+'{{x.pl}}</span></button>'
askq=bal(M,M.index('<div class="q">')); acts=bal(M,M.index('<div class="acts"><button class="btn sm pri">Allow')); acts=rep(acts,'<button class="btn sm pri">','<button class="btn sm pri" onClick="{{x.yes}}">'); acts=rep(acts,'<button class="btn sm">','<button class="btn sm" onClick="{{x.no}}">')
A='<section class="blk"><div class="bt">Sessions in other folders<button class="more" onClick="{{showAll}}">{{nAll}}</button></div>'+FOR('others','g','<div class="gl">{{g.name}}<span>{{g.n}}</span></div>'+FOR('g.items','x',sess1+IF('x.s_ask',askq+acts)+'</div>'))+'</section>'
s2=rep(secs[1],'<button class="more">','<button class="more" onClick="{{goDev}}">')
det=el('ChatTools','<aside class="rc" aria-label="Session details">'); dsec=[]; i=0
while (i:=det.find('<section class="blk">',i))>=0: b=bal(det,i); dsec.append(b); i+=len(b)
d1=rep(dsec[0],'<button class="more"','<button class="more" onClick="{{fDetails}}"'); ssd=bal(d1,d1.index('<div class="ss">')); d1=d1.replace(ssd,'<div class="ss"><button class="hd" data-w="1">'+IF('stAsk',G_ASK)+IF('stWork',G_WORK)+IF('stDone',G_DONE)+'<span class="nm ell">{{curName}}</span><span class="tm">{{curTm}}</span><span class="pl">'+FOLD+'{{curPl}}</span></button></div>')
d1=re.sub(r'<b>Working · 1 m</b>','<b>{{curState}}</b>',d1); d1=re.sub(r'<b>Sonnet 5\.5 · High</b>','<b>{{model}}</b>',d1); d1=rep(d1,'<b>Ask first</b>','<b>{{mode}}</b>')
d2=dsec[1].replace('<div class="kv2"><span>git</span><b>0%</b></div>','')
right=IF('showR','<aside class="rc" aria-label="Activity">'+IF('activity',A+s2+secs[2])+IF('details',d1+d2)+'</aside>')
work=IF('work',lc+'<main class="cc" style="{{ccStyle}}"><div class="panes">'+chat+filep+empty+'</div>'+dock+'</main>'+right)
# ---- sessions
S=B['Sessions']; sl=bal(S,S.index('<aside class="lc w"'))
fr=re.findall(r'<button class="fr[^"]*"[^>]*>.*?</button>',sl,re.S)
for k,(b,c,f,n) in enumerate(zip(fr,('cAll','cNeed','cWk','cDn'),('fAll','fNeed','fWk','fDn'),('nAllN','nAsk','nWork','nDone'))):
    nb=re.sub(r'<button class="[^"]*"',f'<button class="{{{{{c}}}}}" onClick="{{{{{f}}}}}"',b,1); nb=re.sub(r'<span class="n">\d+</span>',f'<span class="n">{{{{{n}}}}}</span>',nb); sl=rep(sl,b,nb)
pi={k:re.findall(SVG,b,re.S)[0] for k,b in (('lap',fr[4]),('fold',fr[5]),('desk',fr[8]))}
i=sl.index(fr[4]); j=sl.index('<div class="lfoot">')
sl=sl[:i]+FOR('places','p','<button class="{{p.c}}" style="--d:{{p.d}}" onClick="{{p.go}}">'+''.join(IF('p.'+k,v) for k,v in pi.items())+'{{p.name}}<span class="n">{{p.n}}</span></button>')+sl[j:]
sl=re.sub(r'<button class="btn pri"[^>]*>','<button class="btn pri" onClick="{{openNew}}">',sl)
pg=bal(S,S.index('<main class="page" aria-label="Running sessions">')); ph=bal(pg,pg.index('<div class="ph">')); ph=rep(ph,'8 on 2 computers','{{sub}}'); ph=rep(ph,'<input placeholder="Filter by name"','<input placeholder="Filter by name" value="{{sf}}" onInput="{{onSf}}"')
wi=re.findall(SVG,pg[pg.index('<span class="wn">'):],re.S)[0]; wn='<span class="wn">'+IF('x.hasWin',wi+'{{x.win}}')+'</span>'; pl='<span class="pl">'+FOLD+'{{x.pl}}</span>'
rowp=lambda c:c+gl('x.')+'<span class="nm ell">{{x.name}}</span>'+pl+wn+'<span class="now ell">{{x.now}}</span><span class="tm">{{x.tm}}</span></button>'
rows=IF('x.s_ask','<div class="ss w ask">'+rowp('<button class="hd" onClick="{{x.open}}">').replace('{{x.now}}','')+'<div class="qr"><pre><span>{{x.qk}}</span> {{x.qv}}</pre><button class="btn sm pri" onClick="{{x.yes}}">Allow</button><button class="btn sm" onClick="{{x.always}}">Always allow</button><button class="btn sm" onClick="{{x.no}}">Deny</button></div></div>')+IF('x.plainRow','<div class="ss w">'+rowp('<button class="hd" onClick="{{x.pick}}">')+'</div>')+IF('x.sel','<div class="ss w sel"><div class="hd">'+gl('x.')+'<button class="nm ell" data-w="1" aria-current="true">{{x.name}}</button>'+pl+wn+'<span class="now acts"><button class="btn sm" onClick="{{x.open}}">Open here</button><button class="btn sm" onClick="{{newWin}}">New window</button></span><span class="tm">{{x.tm}}</span></div></div>')
pg='<main class="page" aria-label="Running sessions">'+ph+'<div class="pb" style="overflow-y:auto">'+FOR('sgroups','g','<div class="gl">{{g.name}}<span>{{g.n}}</span></div>'+FOR('g.items','x',rows))+IF('noSess','<div class="empty2">No sessions here.</div>')+'</div></main>'
hc=bal(S,S.index('<aside class="hc"')); hist=[]
for t,dt_,me in re.findall(r'<span class="ti ell">(.*?)</span><span class="dt">(.*?)</span><span class="me ell">(.*?)</span>',hc):
    f,pc,n=me.split(' · '); hist.append(dict(t=t,dt=dt_,f=f,pc=pc,n=n.split()[0]))
hc=hc[:hc.index('<div class="hr sel">')]; hc=rep(hc,'<input placeholder="Search past sessions"','<input placeholder="Search past sessions" value="{{hq}}" onInput="{{onHq}}"')
hh='<span class="ti ell">{{h.t}}</span><span class="dt">{{h.dt}}</span><span class="me ell">{{h.me}}</span>'
hc+='<div style="overflow-y:auto;min-height:0">'+FOR('hist','h',IF('h.sel','<div class="hr sel">'+hh+'<div class="acts"><button class="btn sm pri" onClick="{{h.resume}}">Resume</button><button class="btn sm" onClick="{{h.fork}}">Fork</button><button class="btn sm" onClick="{{newTerm}}">Open as terminal</button></div></div>')+IF('h.not','<button class="hr" onClick="{{h.pick}}" style="width:100%">'+hh+'</button>'))+'</div></aside>'
sessions=IF('sessions',sl+pg+hc)
# new agent popup
po=bal(S,S.index('<div class="pop"')); po=re.sub(r'<div class="pop" style="[^"]*"','<div class="{{newCls}}" style="{{newStyle}}"',po,1)
sel=re.findall(r'<button class="fld sel"',po); assert len(sel)==3
for f in ('nFolder','nModel','nMode'): po=po.replace('<button class="fld sel"',f'<button onClick="{{{{{f}}}}}" class="fld  sel"',1)
po=rep(po,'web-app · MacBook','{{naFolder}}'); po=rep(po,'<span>Opus</span>','<span>{{naModel}}</span>'); po=rep(po,'Ask first','{{naMode}}')
ta=bal(po,po.index('<div class="ta"')); po=rep(po,ta,'<textarea class="ta" aria-label="First message" placeholder="What should Claude do?" style="width:100%;margin-bottom:10px;resize:none;font-family:inherit;box-sizing:border-box" value="{{naText}}" onInput="{{onNa}}" onKeyDown="{{naKey}}"></textarea>')
po=rep(po,'<button class="on">Chat</button><button>Terminal</button>','<button class="{{cNc}}" onClick="{{nChat}}">Chat</button><button class="{{cNt}}" onClick="{{nTerm}}">Terminal</button>'); po=rep(po,'<button class="btn">Cancel','<button class="btn" onClick="{{closePop}}">Cancel'); po=rep(po,'<button class="btn pri">Start','<button class="btn pri" onClick="{{start}}">Start')
po=IF('p_new',po)
# ---- devices
C=B['Computers']; TAG='<span class="tag2">Master</span>'
def item(l,extra=''):
    return FOR(l,'q','<button class="{{q.c}}" onClick="{{q.go}}">'+kic('q.')+'<span class="nm">{{q.name}}'+extra+'</span><span class="stt">'+IF('q.on',G_ON)+IF('q.un',G_OFF)+IF('q.off',G_AGO)+'{{q.stt}}</span>\n<span class="l2">{{q.l2}}</span>'+IF('q.m','<span class="mm"><span>CPU</span><span class="bar"><b style="width:{{q.cpu}}%"></b></span><span class="hi">{{q.cpu}}%</span><span>RAM</span><span class="bar"><b style="width:{{q.ram}}%"></b></span><span class="hi">{{q.ram}}%</span></span>')+'</button>')
plus=ic('Computers','aria-expanded="true"')
dl='<aside class="lc x" aria-label="Devices" style="overflow-y:auto"><div class="lsh dvh">This Mac</div>'+item('dMac',IF('isMaster',TAG))+IF('nPcs','<div class="lsh dvh">Computers<span>{{nPcs}}</span></div>')+item('pcs')+IF('nPhones','<div class="lsh dvh">Phones, tablets and browsers<span>{{nPhones}}</span></div>')+item('phones')+'<div class="lfoot" style="margin-top:0"><button class="btn" onClick="{{openPair}}">'+plus+'Pair a device</button></div></aside>'
def wire(p):
    p=p.replace('<button class="btn ">Rename','<button class="btn" onClick="{{askRename}}">Rename').replace('<button class="btn">Rename','<button class="btn" onClick="{{askRename}}">Rename').replace('<button class="btn dng">Remove','<button class="btn dng" onClick="{{askRemove}}">Remove')
    return p
mini=bal(C,C.index('<main class="page" aria-label="Mac mini">')); mini=wire(mini).replace('<h1>Mac mini</h1>','<h1>{{miniName}}</h1>'); mini=rep(mini,'<button class="btn pri">','<button class="btn pri" onClick="{{newWin}}">'); mini=mini.replace('<button class="kvr frw">','<button class="kvr frw" onClick="{{newWin}}">').replace('<button class="more">Open another','<button class="more" onClick="{{newWin}}">Open another').replace('<div class="ss"><button class="hd">','<div class="ss"><button class="hd" onClick="{{newWin}}">')
mac=bal(D,D.index('<main class="page" aria-label="MacBook">')); mac=wire(mac).replace('<h1>MacBook</h1>','<h1>{{macName}}</h1>'); mac=rep(mac,'Master of 2 computers','{{masterOf}}')
ph0=bal(D,D.index('<main class="page" aria-label="Dina’s iPhone">')); ph0=wire(ph0)
hsv=re.findall(SVG,ph0,re.S); ph0=ph0.replace(hsv[0],kic('d.',True),1); ph0=rep(ph0,'<h1>Dina’s iPhone</h1>','<h1>{{d.name}}</h1>'); ph0=rep(ph0,hsv[1]+'<span class="hi">Connected</span>','<span class="hi">{{d.stt}}</span>'); ph0=rep(ph0,'Opens all 3 computers','{{nOpen}}')
ph0=rep(ph0,'<button class="on">Everything</button><button class="">View only</button>','<button class="{{cEvery}}" onClick="{{setEvery}}">Everything</button><button class="{{cView}}" onClick="{{setView}}">View only</button>'); ph0=rep(ph0,'iPhone · Playdown app','{{d.kind}}'); ph0=rep(ph0,'12 Nov 2026','{{d.when}}'); ph0=rep(ph0,'<span>Now</span>','<span>{{d.seen}}</span>')
stu='<main class="page" aria-label="Studio"><div class="ph tall">'+kic('d.',True)+'<div class="hd2"><div class="hrw"><h1>{{d.name}}</h1></div><div class="hrw"><span class="kv">'+G_OFF+'<span class="hi">Not reachable</span></span><span class="kv">Last seen 3 h ago</span></div></div><span class="sp"></span><button class="btn" onClick="{{askRename}}">Rename</button><button class="btn dng" onClick="{{askRemove}}">Remove</button></div><div class="dvd"><div class="row tall"><span class="lbl">Trying again<small>Its sessions keep running there</small></span></div></div></main>'
devs=IF('devices',dl+IF('isMini',mini)+IF('isMac',mac)+IF('isPhone',ph0)+IF('isStudio',stu))
pair=bal(C,C.index('<div class="pop sd"')); pair=re.sub(r'style="left: 332px; bottom: 134px; width: 456px"','class2="" style="left: 332px; top: 300px; width: 456px"',pair).replace('class2="" ','').replace('class="pop sd"','class="pop nof"'); pair=rep(pair,'4:32','{{left}}'); pair=IF('p_pair',pair)
# ---- dialogs
def dlg(v,w,x): return IF(v,f'<div class="pop nof mid" role="dialog" style="width:{w}px;padding:0"><div class="dlg2">{x}</div></div>')
DB=B['Devices']; ap=bal(DB,DB.index('<div class="dlg2"><h3>Let “Galaxy Tab” connect?')); ap=ap[len('<div class="dlg2">'):-6]
ap=rep(ap,'<button class="on">Everything</button><button class="">View only</button>','<button class="{{apE}}" onClick="{{setApE}}">Everything</button><button class="{{apV}}" onClick="{{setApV}}">View only</button>'); ap=rep(ap,'<button class="btn sm">Deny','<button class="btn sm" onClick="{{apNo}}">Deny'); ap=rep(ap,'<button class="btn sm pri">Approve','<button class="btn sm pri" onClick="{{apYes}}">Approve')
can='<button class="btn sm" onClick="{{closePop}}">Cancel</button>'
dg=dlg('p_approve',420,ap)
dg+=dlg('p_remove',400,'<h3>Remove “{{d.name}}”?</h3><span>{{rmText}}</span><div class="acts">'+can+'<button class="btn sm dng" onClick="{{doRemove}}">Remove</button></div>')
dg+=dlg('p_rename',380,'<h3>Rename device</h3><label class="fld foc"><input aria-label="Device name" value="{{ren}}" onInput="{{onRen}}"></label><div class="acts">'+can+'<button class="btn sm pri" onClick="{{doRename}}">Rename</button></div>')
dg+=dlg('p_savetab',400,'<h3>Save {{ask}}?</h3><span>Your changes are lost if you do not save.</span><div class="acts"><button class="btn sm danger" onClick="{{dontSave}}">Don’t save</button>'+can+'<button class="btn sm pri" onClick="{{saveClose}}">Save</button></div>')
dg+=dlg('p_quit1',420,'<h3>Save changes before quitting?</h3><div class="files">'+FOR('dirtyFiles','f','<span>'+fic('f.')+'{{f.p}}</span>')+'</div><div class="acts"><button class="btn sm danger" onClick="{{quit2}}">Discard changes</button>'+can+'<button class="btn sm pri" onClick="{{quit2}}">Save all</button></div>')
dg+=dlg('p_quit2',440,'<h3>Quit Playdown?</h3><span>{{busyText}}</span>'+FOR('busy','x','<div class="ss {{x.cls}}"><button class="hd" data-w="1">'+gl('x.')+'<span class="nm ell">{{x.name}}</span><span class="tm">{{x.tm}}</span><span class="pl">'+FOLD+'{{x.pl}}</span></button></div>')+'<span>Sessions on Mac mini keep running.</span><div class="acts"><button class="btn sm danger" onClick="{{bye}}">Stop and quit</button>'+can+'<button class="btn sm pri" onClick="{{bye}}">Keep running in background</button></div>')
# place
W=B['Window']; pw=bal(W,W.index('<div class="pop dn pl"')); pw=pw.replace('top:72px','top:72px'); 
pw=pw.replace('<div class="fd cur">','<div class="fd cur" style="cursor:pointer" onClick="{{closePop}}">').replace('<div class="fd hov">','<div class="fd" style="cursor:pointer" onClick="{{otherFolder}}">').replace('<div class="fd ">','<div class="fd" style="cursor:pointer" onClick="{{otherFolder}}">')
hb=re.search(r'<button class="btn sm">'+SVG+'Open in new window</button>',pw,re.S).group(0); pw=pw.replace(hb,''); pw=IF('p_place',pw)
# palette
pa=bal(B['Search'],B['Search'].index('<div class="pal2 abs2"')); lab=bal(pa,pa.index('<label class="pin">')); lab=rep(lab,'<input value="pag"','<input data-pq="1" value="{{pq}}" onInput="{{onPq}}"'); foot=bal(pa,pa.index('<div class="pfoot">')).replace('<span>⌘↵ open to the side</span>','')
pal=IF('p_pal','<div class="scrim" style="z-index:9;background:#04060a99" onClick="{{closePop}}"></div><div class="pal2 abs2" role="dialog" aria-label="Search" style="z-index:10;left:400px;top:72px;width:640px">'+lab+'<div class="pl3">'+IF('hasPs','<div class="gl">Sessions</div>'+FOR('pSess','x','<div class="{{x.sc}}"><button class="hd" onClick="{{x.go}}">'+gl('x.')+'<span class="nm ell">{{x.name}}</span><span class="tm">{{x.tm}}</span><span class="pl">'+FOLD+'{{x.pl}}</span></button></div>'))+IF('hasPf','<div class="gl">Files</div>'+FOR('pFiles','x','<button class="{{x.c}}" onClick="{{x.go}}">'+fic('x.')+'<span class="n">{{x.name}}</span><span class="path ell">{{x.path}}</span></button>'))+IF('hasPc','<div class="gl">Commands</div>'+FOR('pCmds','x','<button class="{{x.c}}" onClick="{{x.go}}"><span class="n">{{x.name}}</span><span class="path ell"></span>'+IF('x.hasK','<kbd>{{x.kbd}}</kbd>')+'</button>'))+IF('noPal','<div class="empty2">No files, sessions or commands match.</div>')+'</div>'+foot+'</div>')
# settings window
ST=B['Settings']; win=bal(ST,ST.index('<div class="win"')); nav=bal(win,win.index('<nav class="wside"'))
SECTS=['General','Editor','Terminal','Shortcuts','Updates','Accounts and limits','Agent setup','Voice']; panes={}
def isolate(x): return x
for f in ('Settings','SetApp','SetAccounts','SetAgent'):
    for m in re.finditer(r'<div class="wpane"[^>]*>\s*<h1>(.*?)</h1>',B[f]):
        if m.group(1) in SECTS: panes.setdefault(m.group(1),bal(B[f],m.start()))
assert set(panes)==set(SECTS),set(SECTS)-set(panes)
for k,n in enumerate(SECTS):
    m=re.search(r'<button class="sc( sel)?"[^>]*>('+SVG+')'+n+'</button>',nav,re.S); nav=rep(nav,m.group(0),f'<button class="{{{{xc{k}}}}}" onClick="{{{{xg{k}}}}}">{m.group(2)}{n}</button>')
nav=rep(nav,'<div class="lights" aria-hidden="true">','<div class="lights" role="button" aria-label="Close settings" style="cursor:pointer" onClick="{{closePop}}">')
g=panes['General']; g=rep(g,'<button>Auto</button><button class="on">Dark</button><button>Dimmed</button><button>Light</button>','<button onClick="{{tAuto}}">Auto</button><button class="{{cDark}}" onClick="{{tDark}}">Dark</button><button class="{{cDim}}" onClick="{{tDim}}">Dimmed</button><button class="{{cLight}}" onClick="{{tLight}}">Light</button>')
g=rep(g,'<button class="on">Bottom</button><button>Right</button>','<button class="{{cBot}}" onClick="{{toBot}}">Bottom</button><button class="{{cRight}}" onClick="{{toRight}}">Right</button>'); panes['General']=g
setw='<div style="{{setStyle}}"><div class="scrim" onClick="{{closePop}}"></div><div class="win" style="left:270px;top:42px;width:900px;height:816px" role="dialog" aria-label="Settings">'+nav+''.join(f'<div style="flex:1;min-width:0;display:flex"><div style="{{{{x{k}}}}};flex:1;min-width:0;overflow-y:auto">'.replace('<div style="flex:1;min-width:0;display:flex">','')+panes[n]+'</div>' for k,n in enumerate(SECTS))+'</div></div>'
# ---- status bar
sb=el('Main','<footer class="sb">'); i=sb.index('<span class="sp">'); ls,rs_=sb[:i],sb[i:]
ls='<footer class="sb">'+IF('status','<button class="it" data-w="1">'+''.join(IF('fi_'+k,v) for k,v in FI.items())+'<span class="mono hi">{{fpath}}</span>'+IF('dirtyNow','<span class="uns"><i></i>Unsaved</span>')+'</button><i class="v"></i><span class="it">{{lines}}</span>')
m=re.search(r'<button class="it ask">('+SVG+r')<span>2 need you</span></button><button class="it">('+SVG+r')<span>4 working</span></button>',rs_,re.S)
meters=re.search(r'<button class="it">CPU.*?left</span></button><i class="v"></i>',fx,re.S).group(0).replace('<button class="it">','<button class="it" onClick="{{goDev}}">')
rs_=rep(rs_,m.group(0),IF('hasAsk','<button class="it ask" onClick="{{showAsk}}">'+m.group(1)+'<span>{{needText}}</span></button>')+IF('hasWork','<button class="it" onClick="{{showWork}}">'+m.group(2)+'<span>{{nWork}} working</span></button>'))
rs_=rep(rs_,'<span>2 devices</span>','<span>{{nDev}}</span>'); k=rs_.index('{{nDev}}'); b=rs_.rindex('<button class="it">',0,k); rs_=rs_[:b]+IF('meters',meters)+'<button class="it" onClick="{{goDev}}">'+rs_[b+len('<button class="it">'):]
rs_=re.sub(r'<button class="it lit" aria-pressed="true">','<button class="{{cAwake}}" onClick="{{flipAwake}}">',rs_); rs_=rep(rs_,'<span>Awake</span>','<span>{{awakeText}}</span>')
k=rs_.index('<span>Dark</span>'); b=rs_.rindex('<button class="it">',0,k); rs_=rs_[:b]+'<button class="it" onClick="{{flipTheme}}">'+rs_[b+len('<button class="it">'):].replace('<span>Dark</span>','<span>{{themeName}}</span>',1)
for l,c,f in (('Files column','cL','fL'),('Terminal dock','cD','fD'),('Activity column','cR','fR')): rs_=rep(rs_,f'<button class="on" aria-pressed="true" aria-label="{l}">',f'<button class="{{{{{c}}}}}" aria-label="{l}" onClick="{{{{{f}}}}}">')
chk=before('Dialogs','Path copied')
toast=IF('hasToast','<div class="toast2" style="z-index:30;left:50%;bottom:44px;transform:translateX(-50%)">'+'{{toast}}</div>')
gone=IF('gone','<div style="position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;background:var(--pit,var(--low))"><span style="font-size:14px;color:var(--text)">Playdown is closed</span><button class="btn pri" onClick="{{reopen}}">Open Playdown again</button></div>')
body='<div class="{{cls}}" style="width:1440px;height:900px;position:relative" onClick="{{other}}">'+gone+IF('live',mb+tb+'<div class="body">'+work+sessions+devs+'</div>'+ls+rs_+menus+pw+'<div style="position:absolute;left:0;right:0;top:64px;bottom:26px;pointer-events:none"><div style="pointer-events:auto">'+po+pair+'</div></div>'+IF('scrim','<div class="scrim" style="z-index:18"></div>')+dg+pal+setw+toast)+'</div>'
# every wired button is marked, so the root handler can tell "not in the prototype"
body=re.sub(r'<button(?=[^>]*onClick=)(?![^>]*data-w)','<button data-w="1"',body)
css='''body{margin:0}
.o2 .mb button{height:24px;padding:0 6px;margin:0 -6px;border-radius:4px;font:inherit;color:inherit}
.o2 .menu.mbm{z-index:25}
.o2 .cc>.panes{min-width:0}
.o2 .ts .tab{min-width:0}.o2 .ts .tab .tl{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.o2 .ts .tsb{flex:none}
.o2 .fb{flex-wrap:wrap;height:auto;padding-top:5px;padding-bottom:5px}
.o2 .pop{z-index:12}.o2 .pop.nof::after{display:none}
.o2 .pop.mid{z-index:19;left:50%;top:240px;transform:translateX(-50%)}
.o2 .win .wpane{height:auto}
.o2 .hl{width:100%;text-align:left}
.o2 .ta{outline:0}
.o2 .dock.rt .dpos>span,.o2 .dock.rt .tsb[aria-label="Split terminal"]{display:none}.o2 .dock.rt .tsb.w{font-size:0;gap:0}.o2 .dock .ts .tab{flex:none}
.o2 .dock .term{white-space:pre-wrap}
.o2 .chat .c-acts{grid-template-columns:minmax(70px,auto) minmax(0,auto)}.o2 .chat .c-acts .c-btn{min-width:0;white-space:normal}'''
js=open(H+'/data.js').read(); lg=open(H+'/logic.js').read()
FILES=dict(F); code_t=[html.unescape(re.sub(r'<[^>]+>','',x)) for x in re.findall(r'<div class="ln[^"]*"><i>\d+</i><u></u><span>(.*?)</span></div>',M)]; assert len(code_t)==29
FILES['src/api/paging.ts']='\n'.join(x.rstrip() for x in code_t)
js=f'const FILES = {json.dumps(FILES,ensure_ascii=False)};\nconst HIST = {json.dumps(hist,ensure_ascii=False)};\nconst MENUS = {json.dumps(list(x0))};\nconst SECTS = {json.dumps(SECTS)};\n'.replace('</script>','<\\/script>')+js
out=f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Playdown: clickable prototype</title>
<script src="./support.js"></script>
<link rel="stylesheet" href="./tokens.css">
<link rel="stylesheet" href="./chat.css">
<link rel="stylesheet" href="./o2.css">
<link rel="stylesheet" href="./o2a.css">
</head>
<body>
<x-dc>
<helmet>
<style>
{css}
</style>
</helmet>
{body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":1440,"height":900}}}}'>
{js}{lg}</script>
</body>
</html>
'''
holes=set(re.findall(r'\{\{(\w+)\}\}',body)); names=set(re.findall(r'(\w+):',lg))|set(re.findall(r'v\.(\w+)',lg)); print('unknown holes:',sorted(h for h in holes if h not in names and not re.match(r'(x|xc|xg)\d|[moc]_|p_|fi_|(true|false)$',h)and h not in('ff','sq','rows','found','adding','msgs','model','code','preview','find','outline','ol','blocks','pcs','phones','d','busy','toast','ren','text','lines','work','sessions','devices','gone')))
open(f'{P}/O2-Proto.dc.html','w').write(out); print(len(out))
