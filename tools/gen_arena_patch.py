#!/usr/bin/env python3
"""Assemble the "11th battle arena" patch for Super Mario Kart Deluxe (US and EU).

Writes src/arena_patch.rs: for each region, (file offset, expected bytes, new bytes).
The code never holds a data address: it reads them from the table at $EE:2000, which
the editor fills. Usage: gen_arena_patch.py <Deluxe US.sfc> <Deluxe EU.sfc>
"""
import sys, os
from asm65 import asm
HERE = os.path.dirname(os.path.abspath(__file__))
FAR = 0xEE2020
FAR_SRC = '''
isvar:                    ; Z=1 when the arena is the current track (A16, A destroyed)
 lda al VAR
 cmp i2 4b49
 bne r iv1
 lda al TRK
 and i2 00ff
 cmp i2 0017
iv1:
 rtl
mapptr:                   ; -> Y=address, A=bank of the compressed map
 jsl al isvar
 beq r mp1
 lda alX cc0000
 tay
 lda alX cc0002
 and i2 00ff
 rtl
mp1:
 lda al ee2008
 tay
 lda al ee200a
 rtl
ovl:                      ; A8 X16, A=bank of the item list
 sta d 13
 stz d 00
 rep i8 20
 jsl al isvar
 bne r ov1
 lda al ee200c
 sta d 11
 sep i8 20
 lda al ee200e
 sta d 13
 rtl
ov1:
 sep i8 20
 rtl
gate:                     ; X=track*2, DB=8A
 jsl al isvar
 beq r ga1
 lda aX GTAB
 bra r ga2
ga1:
 lda al ee2018
ga2:
 sta a16 0a84
 rtl
zone:                     ; $08 = rectangles, $0C = drop points
 jsl al isvar
 bne r zo1
 lda al ee2010
 sta d 08
 lda al ee2012
 sta d 0a
 lda al ee2014
 sta d 0c
 lda al ee2016
 sta d 0e
zo1:
 ldy i2 0000
 stz a16 0148
 rtl
menuidx:                  ; back to the menu: track -> list index
 jsl al isvar
 beq r mi1
 lda alX 8ba23b
 rtl
mi1:
 lda i2 000a
 rtl
clrvar:                   ; title screen (DB=85, A16): the two STZ replaced by the hook
 stz a16 1f2a
 stz a16 0e60
 lda i2 0000
 sta al VAR
 rtl
maxrow:                   ; rows of the list: 6 on page 1, 5 on page 2 (DB=81)
 lda a16 0b25
 and i2 00ff
 bne r mx1
 lda i2 0500
 rtl
mx1:
 lda i2 0400
 rtl
curpos:                   ; row and column -> cursor position YYXX
 lda a16 1d36
 and i2 00ff
 cmp i2 0005
 bcc r cp0
 lda a16 0b25
 and i2 00ff
 beq r cp5
 lda i2 0004              ; page 2 has no 6th row
 sep i8 20
 sta a16 1d36
 rep i8 20
 bra r cp0
cp5:
 lda i2 0105              ; the 6th row only exists on the right
 sta a16 1d36
cp0:
 lda a16 1d36
 and i2 00ff
 tax
 lda a16 0b25
 and i2 00ff
 bne r cp1
 lda alX ytab
 bra r cp2
cp1:
 lda aX YOLD
cp2:
 and i2 00ff
 xba
 pha
 lda a16 1d37
 and i2 00ff
 beq r cp3
 pla
 ora i2 0089
 rtl
cp3:
 pla
 ora i2 0011
 rtl
dim:                      ; the 11th entry is not "locked"
 lda a16 0b25
 and i2 00ff
 bne r dm1
 stz a16 18a4
dm1:
 rtl
pick:                     ; Y=list index -> A=track; Z=1 when it is already shown
 cpy i2 000a
 bne r pk1
 lda a16 0b25
 and i2 00ff
 bne r pk1
 lda i2 4b49
 cmp a16 0bee
 php
 sta a16 0bee
 lda i2 0017
 bra r pk2
pk1:
 lda i2 0000
 cmp a16 0bee
 php
 sta a16 0bee
 lda aY ORDER
 and i2 00ff
pk2:
 plp
 bne r pk3
 cmp a16 0124
 sta a16 0124
 rtl
pk3:
 sta a16 0124
 cmp i2 ffff              ; Z=0
 rtl
ytab:
 db 20 2c 38 44 50 5c
'''
NEAR_SRC = '''
nmax:
 jsl al maxrow
 rts
ndim:
 jsr a16 DIMOLD
 jsl al dim
 rts
list:
%s
 db 93 5c
 dw name
 dw 0000
name:
'''
REG = {  # menu shift, map hook, zone hook, near block
    'US': (0x00, 0x1EA95, 0x1FDC1, 0x81FF70),
    'EU': (0x78, 0x1EA97, 0x1FDC9, 0x81FF70),
}
def region(name, rom):
    sh, hmap, hzone, near = REG[name]
    g = rom.index(bytes.fromhex('8d840a'), 0xAD7D8) - 3
    gtab = rom[g + 1] | rom[g + 2] << 8
    sym = dict(VAR=0x7E0BEE, TRK=0x7E0124, GTAB=gtab, YOLD=0xC066 + sh, ORDER=0xB996 + sh, DIMOLD=0xC0BD + sh)
    far = asm(FAR_SRC, FAR, sym)
    lst = 0x1C44C + sh
    old = [rom[lst + 4 * i:lst + 4 * i + 4] for i in range(10)]
    Y = [0x20, 0x2C, 0x38, 0x44, 0x50]
    near_src = NEAR_SRC % '\n'.join(' db %02x %02x %02x %02x' % (e[0], Y[i % 5], e[2], e[3]) for i, e in enumerate(old))
    nb = asm(near_src, near, sym)
    out = []
    def put(o, new, old_hex=None):
        cur = rom[o:o + len(new)]
        if old_hex is None: assert set(cur) <= {0} or set(cur) <= {255}, hex(o)
        else: assert rom[o:o + len(old_hex) // 2] == bytes.fromhex(old_hex), (name, hex(o), cur.hex())
        out.append((o, cur, new))
    L = lambda n: b'\x22' + sym[n].to_bytes(3, 'little')
    W = lambda n: (sym[n] & 0xFFFF).to_bytes(2, 'little')
    put(FAR & 0x3FFFFF, far)
    put(near & 0x3FFFFF, nb)
    put(0x5803E, L('clrvar') + b'\xea\xea', '9c2a1f9c600e')
    put(hmap, L('mapptr') + b'\x80\x06' + b'\xea' * 6, 'bf0000cca8bf0200cc29ff00')
    put(0x4ED0A, L('ovl'), '85136400')
    put(g, L('gate') + b'\xea\xea', 'bd%02x%02x8d840a' % (gtab & 255, gtab >> 8))
    put(hzone, L('zone') + b'\xea\xea', 'a000009c4801')
    put(0x1B7CF + sh, L('menuidx'), 'bf3ba28b')
    put(0x1C073 + sh, b'\x20' + W('nmax'), 'a90004')
    put(0x1C088 + sh, L('curpos') + b'\x80' + bytes([0xB6 - 0x8E]), 'ad371d29ff00')
    put(0x1B8E1 + sh, b'\x20' + W('ndim'), '20' + ('%04x' % (0xC0BD + sh))[2:] + ('%04x' % (0xC0BD + sh))[:2])
    put(0x1B9CC + sh, L('pick') + b'\x80\x06' + b'\xea' * 6)if False else out.append((0x1B9CC + sh, rom[0x1B9CC + sh:0x1B9CC + sh + 12], L('pick') + b'\x80\x06' + b'\xea' * 6))
    assert rom[0x1B9CC + sh + 3:0x1B9CC + sh + 12] == bytes.fromhex('29ff00cd24018d2401')
    put(0x1C3A3 + sh, b'\xa0' + W('list'), 'a0' + '%02x' % ((0xC44C + sh) & 255) + 'c4')
    for a in (0x1C37C, 0x1B914, 0x1B97D): put(a + sh, b'\xa0\x0b', 'a00a')
    assert len(near_src) and (near & 0xFFFF) + len(nb) + 13 <= 0xFFFF
    return out, (sym['name'] & 0x3FFFFF)
def main():
    s = '// Generated by tools/gen_arena_patch.py. Do not edit.\n\npub struct ArenaPatch {\n    /// (file offset, original bytes, patched bytes)\n    pub hunks: &\'static [(usize, &\'static [u8], &\'static [u8])],\n    /// File offset of the arena name shown in the menu.\n    pub name: usize,\n}\n'
    for name, f in zip(('US', 'EU'), sys.argv[1:]):
        h, nm = region(name, open(f, 'rb').read())
        fmt = lambda b: '&[' + ', '.join('0x%02x' % x for x in b) + ']'
        s += "\n#[rustfmt::skip]\npub static %s: ArenaPatch = ArenaPatch {\n    hunks: &[\n%s\n    ],\n    name: 0x%x,\n};\n" % (name, '\n'.join('        (0x%x, %s, %s),' % (o, fmt(a), fmt(b)) for o, a, b in h), nm)
        print(name, 'far', len(h[0][2]), 'near', len(h[1][2]), 'name', hex(nm))
    open(os.path.join(HERE, '..', 'src', 'arena_patch.rs'), 'w').write(s)
main()
