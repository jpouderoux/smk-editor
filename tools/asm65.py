"""Tiny 65816 assembler used by gen_arena_patch.py."""
import re
from d65 import OP
IDX={}
for i,o in enumerate(OP): IDX[o[0],o[1] if len(o)>1 else '']=i
def asm(src,org,sym):
    """tiny 65816 assembler: 'op mode value' lines, labels 'x:', widths given by mode (i1/i2 = 8/16-bit immediate)"""
    for ps in (0,1):
        pc=org; out=bytearray(); 
        for l in src.split('\n'):
            l=l.split(';')[0].strip()
            if not l: continue
            if l.endswith(':'): sym[l[:-1]]=pc; continue
            p=l.split(); op=p[0]; mode=p[1] if len(p)>1 else ''; v=0
            if len(p)>2:
                try: v=int(p[2],16)
                except ValueError: v=sym.get(p[2],pc if ps==0 else None); assert v is not None,l
            if op=='db': b=bytes(int(x,16) for x in p[1:])
            elif op=='dw': b=b''.join((int(x,16) if re.fullmatch('[0-9a-f]{4}',x) else sym.get(x,0)&0xffff).to_bytes(2,'little') for x in p[1:])
            else:
                m={'i1':None,'i2':None}.get(mode,mode)
                if m is None: m=[k for k in ('m','x','i8') if (op,k) in IDX][0]
                c=IDX[op,m]; n={'i1':1,'i2':2}.get(mode) or (0 if mode in('','a') else 1 if mode in('d','dl','dX','r','i8','sr') else 3 if mode in('al','alX') else 2)
                if mode=='r': v=(v-(pc+2)); assert ps==0 or -128<=v<128; v&=255
                b=bytes([c])+(v&((1<<8*n)-1)).to_bytes(n,'little')
            out+=b; pc+=len(b)
    return bytes(out)
