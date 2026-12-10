#!/usr/bin/env python3
"""T-151. Para cada .rs del núcleo: refs externas al módulo y pub fn usadas fuera del fichero."""
import os, re, collections
K=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..','..','kernel','src')
K=os.path.normpath(K)
files=[]
for d,_,fs in os.walk(K):
    for f in fs:
        if f.endswith('.rs'): files.append(os.path.join(d,f))
src={f:open(f,encoding='utf-8',errors='replace').read() for f in files}
# índice de identificadores por fichero
tok=re.compile(r'[A-Za-z_][A-Za-z0-9_]*')
cnt={f:collections.Counter(tok.findall(s)) for f,s in src.items()}
res=[]
for f,s in src.items():
    rel=f[len(K)+1:]
    stem=os.path.basename(f)[:-3]
    mod=os.path.basename(os.path.dirname(f)) if stem=='mod' else stem
    if rel in ('main.rs',): continue
    scope = os.path.dirname(f) if stem=='mod' else f
    ext=[g for g in files if not g.startswith(scope)]
    refmod=sum(1 for g in ext if re.search(r'\b%s::'%re.escape(mod),src[g]) or re.search(r'use [^;]*\b%s\b'%re.escape(mod),src[g]))
    pubs=set(re.findall(r'^\s*pub(?:\([a-z]+\))?\s+(?:const\s+|unsafe\s+|extern "C"\s+)*fn\s+([a-z_][a-z0-9_]*)',s,re.M))
    used=[p for p in pubs if sum(cnt[g][p] for g in ext)>0]
    lines=s.count('\n')
    res.append((rel,lines,refmod,len(pubs),len(used)))
res.sort(key=lambda r:(r[2]>0, r[4]/(r[3] or 1), -r[1]))
print("%-45s %6s %5s %5s %5s"%("fichero","líneas","refs","pubfn","usadas"))
for r in res:
    if r[2]==0 or (r[3]>=3 and r[4]/r[3]<0.34):
        print("%-45s %6d %5d %5d %5d"%r)
