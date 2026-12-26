import sys,numpy as np
T="""brk i8;ora dx;cop i8;ora sr;tsb d;ora d;asl d;ora dl;php;ora m;asl a;phd;tsb a16;ora a16;asl a16;ora al
bpl r;ora dy;ora di;ora sy;trb d;ora dX;asl dX;ora ly;clc;ora aY;inc a;tcs;trb a16;ora aX;asl aX;ora alX
jsr a16;and dx;jsl al;and sr;bit d;and d;rol d;and dl;plp;and m;rol a;pld;bit a16;and a16;rol a16;and al
bmi r;and dy;and di;and sy;bit dX;and dX;rol dX;and ly;sec;and aY;dec a;tsc;bit aX;and aX;rol aX;and alX
rti;eor dx;wdm i8;eor sr;mvp mv;eor d;lsr d;eor dl;pha;eor m;lsr a;phk;jmp a16;eor a16;lsr a16;eor al
bvc r;eor dy;eor di;eor sy;mvn mv;eor dX;lsr dX;eor ly;cli;eor aY;phy;tcd;jml al;eor aX;lsr aX;eor alX
rts;adc dx;per rl;adc sr;stz d;adc d;ror d;adc dl;pla;adc m;ror a;rtl;jmp ai;adc a16;ror a16;adc al
bvs r;adc dy;adc di;adc sy;stz dX;adc dX;ror dX;adc ly;sei;adc aY;ply;tdc;jmp axi;adc aX;ror aX;adc alX
bra r;sta dx;brl rl;sta sr;sty d;sta d;stx d;sta dl;dey;bit m;txa;phb;sty a16;sta a16;stx a16;sta al
bcc r;sta dy;sta di;sta sy;sty dX;sta dX;stx dY;sta ly;tya;sta aY;txs;txy;stz a16;sta aX;stz aX;sta alX
ldy x;lda dx;ldx x;lda sr;ldy d;lda d;ldx d;lda dl;tay;lda m;tax;plb;ldy a16;lda a16;ldx a16;lda al
bcs r;lda dy;lda di;lda sy;ldy dX;lda dX;ldx dY;lda ly;clv;lda aY;tsx;tyx;ldy aX;lda aX;ldx aY;lda alX
cpy x;cmp dx;rep i8;cmp sr;cpy d;cmp d;dec d;cmp dl;iny;cmp m;dex;wai;cpy a16;cmp a16;dec a16;cmp al
bne r;cmp dy;cmp di;cmp sy;pei d;cmp dX;dec dX;cmp ly;cld;cmp aY;phx;stp;jml ail;cmp aX;dec aX;cmp alX
cpx x;sbc dx;sep i8;sbc sr;cpx d;sbc d;inc d;sbc dl;inx;sbc m;nop;xba;cpx a16;sbc a16;inc a16;sbc al
beq r;sbc dy;sbc di;sbc sy;pea a16;sbc dX;inc dX;sbc ly;sed;sbc aY;plx;xce;jsr axi;sbc aX;inc aX;sbc alX"""
OP=[o.strip().split() for l in T.split('\n') for o in l.split(';')]
F=dict(d='$%02x',dx='($%02x,x)',sr='$%02x,s',dl='[$%02x]',dy='($%02x),y',di='($%02x)',sy='($%02x,s),y',dX='$%02x,x',dY='$%02x,y',ly='[$%02x],y',i8='#$%02x',a16='$%04x',al='$%06x',aY='$%04x,y',aX='$%04x,x',alX='$%06x,x',ai='($%04x)',axi='($%04x,x)',ail='[$%04x]')
import os
SD=os.path.dirname(os.path.abspath(__file__))
def dis(rom,a,end,m,x,fl=None,out=print):
    while a<end:
        f=0
        if fl is not None and fl[a]: f=int(fl[a]); m,x=f&1,f>>1&1
        o=lambda k:rom[((a&0x3f0000)|((a+k)&0xffff))&0x3fffff]
        n=OP[o(0)]; t=n[1] if len(n)>1 else ''
        if t in('d','dx','sr','dl','dy','di','sy','dX','dY','ly','i8','r'): L=2
        elif t in('al','alX'): L=4
        elif t in('m','x'): L=2 if (m if t=='m' else x) else 3
        elif t in('','a'): L=1
        else: L=3
        v=sum(o(1+i)<<8*i for i in range(L-1))
        if t=='r': s='$%06x'%(a+2+(v^128)-128)
        elif t=='rl': s='$%06x'%((a&0xff0000)|(a+3+v&0xffff))
        elif t in('m','x'): s='#$%0*x'%(2*(L-1),v)
        elif t=='mv': s='$%02x->$%02x'%(v>>8,v&255)
        elif t=='a': s='a'
        else: s=F[t]%v if t in F else ''
        out('%06x%s %-11s %s %s'%(a,'*' if f else ' ',bytes(o(i) for i in range(L)).hex(),n[0],s))
        if n[0]=='rep': m&=~(v>>5&1);x&=~(v>>4&1)
        if n[0]=='sep': m|=v>>5&1;x|=v>>4&1
        if n[0] in('rts','rtl','rti','jmp','jml','bra','brl') : out('')
        a+=L
if __name__=='__main__':
    rom=open('/home/joachim/dev/outrun/roms/smkdeluxe/Super Mario Kart Deluxe (USA).sfc' if len(sys.argv)<4 or not sys.argv[3].endswith('.sfc') else sys.argv[3],'rb').read()
    fl=np.load(SD+'/fl.npy',mmap_mode='r')
    for r in sys.argv[1].split(','):
        p,q=r.split('-'); print('---',r); dis(rom,int(p,16),int(q,16),0,0,fl)
