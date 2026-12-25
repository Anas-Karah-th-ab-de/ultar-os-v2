#!/usr/bin/env python3
"""Trägt den Stand je Nummer (stand/*.tsv) in docs/OFFEN-PLAN.md (alte Form) ein: E -> eine Zeile unter „Erledigt“, sonst Stand vorn in die Zelle.
   anwenden.py <OFFEN-PLAN.md> [--schreiben]"""
import glob,re,sys,collections
W={'G':'Gerätetest fehlt','C':'Code fehlt noch','I':'braucht den Inhaber','H':'Hardware fehlt','Z':'zurückgestellt'}
S={}
for f in glob.glob('/home/claude/prod/w4/stand/*.tsv'):
    for l in open(f):
        t=l.rstrip('\n').split('\t')
        if len(t)>=4 and re.match(r'^\d+\.\d+[a-z]?$',t[0]): S[t[0]]=t[1:4]
def zellen(l):
    # Spalten an senkrechten Strichen, die weder maskiert noch in `Code` stehen
    r=[];a='';code=False;i=0
    while i<len(l):
        c=l[i]
        if c=='\\' and i+1<len(l): a+=l[i:i+2]; i+=2; continue
        if c=='`': code=not code
        if c=='|' and not code: r.append(a); a=''
        else: a+=c
        i+=1
    r.append(a); return r
def titel(z):
    m=re.match(r'\s*(~~)?\*\*(.+?)\*\*',z)
    if m and not re.match(r'2\d\.12\.2026',m[2]): return m[2].rstrip(' .:'),z[m.end():].lstrip(' .:')
    # sonst die ersten Woerter bis zum ersten Satzende
    t=re.sub(r'\*\*|~~','',z).strip(); s=re.split(r'(?<=[a-zäöüß0-9)“])[.:;] |\s–\s',t,maxsplit=1)[0]
    return s[:110].rstrip(' .:'),z.strip()
p=sys.argv[1]; L=open(p,encoding='utf-8').read().split('\n'); out=[]; fertig=[]; sec=''; n=collections.Counter(); schief=[]; gesehen=set()
for l in L:
    if l.startswith('## '): sec=l
    m=re.match(r'^\| \*{0,2}(\d+\.\d+[a-z]?)\*{0,2} \|',l)
    if not m or not sec.startswith('## A.') or m[1] not in S: out.append(l); continue
    nr=m[1]; st,satz,beleg=S[nr]; z=zellen(l); gesehen.add(nr); n[st]+=1
    if len(z)!=6: schief.append((nr,len(z)))
    satz=satz.strip().replace('|','\\|'); beleg=beleg.strip().replace('|','\\|'); t,rest=titel(z[2])
    if st=='E': fertig.append(f'| {nr} | {t}: {satz} (PROD-1, 25.12.2026) | {beleg} |'); continue
    z[2]=f' **{t}.** **Stand 25.12.2026: {W[st]}.** {satz} **Bisher:** {rest.strip()} '
    out.append('|'.join(z))
i=next(k for k,l in enumerate(out) if l.startswith('## Erledigt')); k=next(j for j in range(i,len(out)) if out[j].startswith('|---'))+1
out[k:k]=fertig
print('eingetragen',len(gesehen),dict(n),'schief',schief,'ohne Stand',[x for x in S if x not in gesehen])
if '--schreiben' in sys.argv: open(p,'w',encoding='utf-8').write('\n'.join(out))
else: open('/tmp/plan-neu.md','w',encoding='utf-8').write('\n'.join(out))
