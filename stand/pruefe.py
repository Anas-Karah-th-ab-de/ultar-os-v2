import glob,collections
Z={}
for l in open('/home/claude/prod/w4/stand/zuordnung.txt'):
    b,*n=l.split()
    for x in n: Z[x]=b
S={}; c=collections.Counter(); fehler=[]
for f in glob.glob('/home/claude/prod/w4/stand/*.tsv'):
    for l in open(f):
        l=l.rstrip('\n')
        if not l.strip() or l.startswith('#') or l.startswith('Nr\t'): continue
        t=l.split('\t')
        if len(t)<4: fehler.append((f,l[:60])); continue
        if t[0] in S: fehler.append(('doppelt',t[0]))
        if t[0] not in Z: fehler.append(('unbekannt',t[0]))
        if t[1] not in 'EGCIHZ': fehler.append(('Stand',t[0],t[1]))
        S[t[0]]=t[1:]; c[t[1]]+=1
print(len(S),'von 211',dict(c)); print('fehlt:',' '.join(f'{n}({b})' for n,b in Z.items() if n not in S)); print(fehler)
print('C:',' '.join(n for n in Z if S.get(n,['?'])[0]=='C')); print('G:',' '.join(n for n in Z if S.get(n,['?'])[0]=='G'))
