def dec(b,o,maxn=0x20000):
    out=bytearray()
    while True:
        v=b[o];o+=1
        if v==0xff: return bytes(out),o
        c=v>>5
        if c==7: c=(v>>2)&7; n=((v&3)<<8|b[o])+1; o+=1
        else: n=(v&31)+1
        if c==0: out+=b[o:o+n];o+=n
        elif c==1: out+=bytes([b[o]])*n;o+=1
        elif c==2: out+=(b[o:o+2]*(n//2+1))[:n];o+=2
        elif c==3: out+=bytes((b[o]+i)&255 for i in range(n));o+=1
        else:
            if c in(4,5): p=b[o]|b[o+1]<<8;o+=2
            else: p=len(out)-b[o];o+=1
            x=0xff if c in(5,7) else 0
            if p<0 or p>=len(out): raise ValueError('ptr')
            for i in range(n): out.append(out[p+i]^x)
        if len(out)>maxn: raise ValueError('big')
def enc(d):
    out=bytearray(); lit=bytearray(); i=0; N=len(d)
    def cmd(c,n):
        n-=1
        return bytes([c<<5|n]) if n<32 else bytes([0xe0|c<<2|n>>8,n&255])
    def flush():
        nonlocal lit
        while lit: k=lit[:1000]; out.extend(cmd(0,len(k))+k); lit=lit[1000:]
    idx={}
    while i<N:
        best=(0,0,b'')
        n=1
        while i+n<N and n<1000 and d[i+n]==d[i]: n+=1
        best=(n-2,n,(1,bytes([d[i]])))
        n=2
        while i+n<N and n<1000 and d[i+n]==d[i+n-2]: n+=1
        if n-3>best[0] and i+1<N: best=(n-3,n,(2,bytes(d[i:i+2])))
        n=1
        while i+n<N and n<1000 and d[i+n]==(d[i]+n)&255: n+=1
        if n-2>best[0]: best=(n-2,n,(3,bytes([d[i]])))
        for p in idx.get(bytes(d[i:i+4]),())[-300:]:
            n=4
            while i+n<N and n<1000 and p+n<i and d[p+n]==d[i+n]: n+=1
            if n-3>best[0]: best=(n-3,n,(4,bytes([p&255,p>>8])))
        s,n,a=best
        if s<=0: n=1; lit.append(d[i])
        else: flush(); out.extend(cmd(a[0],n)+a[1])
        for k in range(i,i+n): idx.setdefault(bytes(d[k:k+4]),[]).append(k)
        i+=n
    flush(); out.append(0xff); assert dec(out,0)[0]==bytes(d); return bytes(out)
