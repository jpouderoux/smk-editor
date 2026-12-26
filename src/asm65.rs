//! Tiny 65816 assembler, for the code added to the game.
//!
//! One instruction per line: name, mode, operand (hexadecimal, or a name). Modes: `i1`/`i2` immediate of 1 or 2 bytes,
//! `d` direct page, `a16` absolute, `al` long, `r` short jump, `X`/`Y` at the end for an index, none if there is no operand.
//! `name:` is a label, `;` starts a comment.
use std::collections::HashMap;

const OPCODES: &str = "brk i8;ora dx;cop i8;ora sr;tsb d;ora d;asl d;ora dl;php;ora m;asl a;phd;tsb a16;ora a16;asl a16;ora al;\
bpl r;ora dy;ora di;ora sy;trb d;ora dX;asl dX;ora ly;clc;ora aY;inc a;tcs;trb a16;ora aX;asl aX;ora alX;\
jsr a16;and dx;jsl al;and sr;bit d;and d;rol d;and dl;plp;and m;rol a;pld;bit a16;and a16;rol a16;and al;\
bmi r;and dy;and di;and sy;bit dX;and dX;rol dX;and ly;sec;and aY;dec a;tsc;bit aX;and aX;rol aX;and alX;\
rti;eor dx;wdm i8;eor sr;mvp mv;eor d;lsr d;eor dl;pha;eor m;lsr a;phk;jmp a16;eor a16;lsr a16;eor al;\
bvc r;eor dy;eor di;eor sy;mvn mv;eor dX;lsr dX;eor ly;cli;eor aY;phy;tcd;jml al;eor aX;lsr aX;eor alX;\
rts;adc dx;per rl;adc sr;stz d;adc d;ror d;adc dl;pla;adc m;ror a;rtl;jmp ai;adc a16;ror a16;adc al;\
bvs r;adc dy;adc di;adc sy;stz dX;adc dX;ror dX;adc ly;sei;adc aY;ply;tdc;jmp axi;adc aX;ror aX;adc alX;\
bra r;sta dx;brl rl;sta sr;sty d;sta d;stx d;sta dl;dey;bit m;txa;phb;sty a16;sta a16;stx a16;sta al;\
bcc r;sta dy;sta di;sta sy;sty dX;sta dX;stx dY;sta ly;tya;sta aY;txs;txy;stz a16;sta aX;stz aX;sta alX;\
ldy x;lda dx;ldx x;lda sr;ldy d;lda d;ldx d;lda dl;tay;lda m;tax;plb;ldy a16;lda a16;ldx a16;lda al;\
bcs r;lda dy;lda di;lda sy;ldy dX;lda dX;ldx dY;lda ly;clv;lda aY;tsx;tyx;ldy aX;lda aX;ldx aY;lda alX;\
cpy x;cmp dx;rep i8;cmp sr;cpy d;cmp d;dec d;cmp dl;iny;cmp m;dex;wai;cpy a16;cmp a16;dec a16;cmp al;\
bne r;cmp dy;cmp di;cmp sy;pei d;cmp dX;dec dX;cmp ly;cld;cmp aY;phx;stp;jml ail;cmp aX;dec aX;cmp alX;\
cpx x;sbc dx;sep i8;sbc sr;cpx d;sbc d;inc d;sbc dl;inx;sbc m;nop;xba;cpx a16;sbc a16;inc a16;sbc al;\
beq r;sbc dy;sbc di;sbc sy;pea a16;sbc dX;inc dX;sbc ly;sed;sbc aY;plx;xce;jsr axi;sbc aX;inc aX;sbc alX";

pub struct Code {
    pub bytes: Vec<u8>,
    names: HashMap<String, u32>,
}

impl Code {
    /// Address of a label
    pub fn at(&self, label: &str) -> u32 {
        self.names[label]
    }
}

/// Assemble at the CPU address `origin`. The code is ours: a mistake in it is a bug of the program.
pub fn assemble(source: &str, origin: u32, names: &[(&str, u32)]) -> Code {
    let table: HashMap<(&str, &str), u8> = OPCODES.split(';').enumerate().map(|(i, o)| (o.split_once(' ').unwrap_or((o, "")), i as u8)).collect();
    let mut code = Code { bytes: vec![], names: names.iter().map(|(n, v)| (n.to_string(), *v)).collect() };
    for last in [false, true] {
        code.bytes.clear();
        for line in source.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            let pc = origin + code.bytes.len() as u32;
            if line.is_empty() {
                continue;
            }
            if let Some(label) = line.strip_suffix(':') {
                code.names.insert(label.into(), pc);
                continue;
            }
            let word: Vec<&str> = line.split_whitespace().collect();
            let number = |s: &str| match u32::from_str_radix(s, 16) {
                Ok(v) => v,
                Err(_) => code.names.get(s).copied().unwrap_or_else(|| if last { panic!("65816: unknown name in \"{line}\"") } else { pc }),
            };
            if word[0] == "db" {
                let b: Vec<u8> = word[1..].iter().map(|w| number(w) as u8).collect();
                code.bytes.extend(b);
                continue;
            }
            let mode = word.get(1).copied().unwrap_or("");
            let find = |m: &str| table.get(&(word[0], m)).copied();
            let op = if matches!(mode, "i1" | "i2") { find("m").or(find("x")).or(find("i8")) } else { find(mode) };
            let op = op.unwrap_or_else(|| panic!("65816: \"{line}\""));
            let mut v = word.get(2).map_or(0, |w| number(w));
            let size = match mode {
                "" | "a" => 0,
                "i1" | "i8" | "d" | "dl" | "dX" | "dY" | "ly" | "sr" | "r" => 1,
                "al" | "alX" => 3,
                _ => 2,
            };
            if mode == "r" {
                let jump = v as i64 - (pc as i64 + 2);
                assert!(!last || (-128..128).contains(&jump), "65816: jump too long, \"{line}\"");
                v = jump as u32;
            }
            code.bytes.push(op);
            code.bytes.extend(&v.to_le_bytes()[..size]);
        }
    }
    code
}
