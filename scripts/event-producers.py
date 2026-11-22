#!/usr/bin/env python3
"""List the kernel sites that construct each event kind (test modules excluded): the first step
of the duplicated-path audit (docs/archive/reports/2026-11-21-path-audit.md). An event with several
producers is a suspect until each path is shown to carry the same properties. Heuristic: some
match arms are counted as producers; read the sites."""
import re, os, collections
root=os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'crates', 'tcg-kernel', 'src')
sites=collections.defaultdict(list)
for d,_,fs in os.walk(root):
    for f in fs:
        if not f.endswith('.rs'): continue
        p=os.path.join(d,f); lines=open(p).read().split('\n')
        cut=next((j for j,x in enumerate(lines) if x.strip()=='#[cfg(test)]'), len(lines)); lines=lines[:cut]
        for i,l in enumerate(lines):
            if l.strip().startswith('//'): continue
            for m in re.finditer(r'Event::([A-Z][A-Za-z]+)\b', l):
                k=m.group(1); rest=l[m.end():]; before=l[:m.start()]
                # pattern contexts
                if 'matches!(' in before or 'if let' in before or 'let Event' in before or re.search(r'\|\s*$', before.strip()+' ') and '=>' in l:
                    continue
                # a match arm: the arm's pattern ends with => on this or a following line
                tail=' '.join([rest]+lines[i+1:i+6])
                depth=0; arm=False
                for ch in tail:
                    if ch in '{(': depth+=1
                    elif ch in '})':
                        depth-=1
                        if depth<0: break
                    elif ch=='=' and depth==0:
                        arm = True; break
                    elif ch in ',;' and depth==0: break
                if arm and re.match(r'\s*(\{[^}]*\}|\([^)]*\))?\s*(if [^=]*)?=>', tail): continue
                if re.match(r'\s*(\{[^}]*\}|\([^)]*\))?\s*(\||=>)', tail): continue
                sites[k].append(f"{os.path.relpath(p,root)}:{i+1}")
for k in sorted(sites, key=lambda k:-len(sites[k])):
    print(f"{len(sites[k]):3} {k}: {' '.join(sites[k][:12])}")
