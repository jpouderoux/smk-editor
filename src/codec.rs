//! The LZ/RLE compression of Super Mario Kart.
use std::collections::HashMap;

/// Decompress the block at `pos`. Returns the data and the position after the block.
pub fn decompress(src: &[u8], mut pos: usize) -> Result<(Vec<u8>, usize), String> {
    const MAX: usize = 0x1_0000;
    let eof = || "compressed data runs past the end of the ROM".to_string();
    let mut out: Vec<u8> = Vec::new();
    loop {
        let c = *src.get(pos).ok_or_else(eof)?;
        pos += 1;
        if c == 0xff {
            return Ok((out, pos));
        }
        let (cmd, len) = if c >> 5 == 7 {
            let low = *src.get(pos).ok_or_else(eof)? as usize;
            pos += 1;
            ((c >> 2) & 7, (((c & 3) as usize) << 8 | low) + 1)
        } else {
            (c >> 5, (c & 31) as usize + 1)
        };
        let args = match cmd {
            0 => len,
            1 | 3 | 6 | 7 => 1,
            _ => 2,
        };
        let a = src.get(pos..pos + args).ok_or_else(eof)?;
        pos += args;
        match cmd {
            0 => out.extend_from_slice(a),
            1 => out.extend(std::iter::repeat_n(a[0], len)),
            2 => out.extend((0..len).map(|i| a[i & 1])),
            3 => out.extend((0..len).map(|i| a[0].wrapping_add(i as u8))),
            _ => {
                let from = if cmd < 6 {
                    a[0] as usize | (a[1] as usize) << 8
                } else {
                    out.len().checked_sub(a[0] as usize).ok_or("bad back reference")?
                };
                let mask = if cmd & 1 == 1 { 0xff } else { 0 };
                for i in 0..len {
                    // One theme of the original game reads past what is written: that RAM is 0.
                    let b = out.get(from + i).copied().unwrap_or(0);
                    out.push(b ^ mask);
                }
            }
        }
        if out.len() > MAX {
            return Err("decompressed data is too large".into());
        }
    }
}

fn command(out: &mut Vec<u8>, cmd: u8, len: usize) {
    let n = len - 1;
    if n < 32 {
        out.push(cmd << 5 | n as u8);
    } else {
        out.push(0xe0 | cmd << 2 | (n >> 8) as u8);
        out.push(n as u8);
    }
}

pub fn compress(d: &[u8]) -> Vec<u8> {
    // The European game mishandles commands whose size is a multiple of 256: never emit them.
    const MAX: usize = 1000;
    let fix = |n: usize| if n % 256 == 0 { n - 1 } else { n };
    let mut out = Vec::new();
    let mut seen: HashMap<[u8; 4], Vec<usize>> = HashMap::new();
    let (mut i, mut lit) = (0, 0);
    let flush = |out: &mut Vec<u8>, mut from: usize, to: usize| {
        while from < to {
            let n = fix((to - from).min(MAX));
            command(out, 0, n);
            out.extend_from_slice(&d[from..from + n]);
            from += n;
        }
    };
    while i < d.len() {
        let run = |ok: &dyn Fn(usize) -> bool, start: usize| {
            let mut n = start;
            while i + n < d.len() && n < MAX && ok(n) {
                n += 1;
            }
            if n > 1 { fix(n) } else { n }
        };
        // (gain, length, command, arguments)
        let mut best = (0isize, 1usize, 0u8, [0u8; 2], 0usize);
        let mut offer = |n: usize, cmd: u8, arg: [u8; 2], args: usize| {
            let gain = n as isize - args as isize - 1;
            if gain > best.0 {
                best = (gain, n, cmd, arg, args);
            }
        };
        offer(run(&|n| d[i + n] == d[i], 1), 1, [d[i], 0], 1);
        if i + 1 < d.len() {
            offer(run(&|n| d[i + n] == d[i + n - 2], 2), 2, [d[i], d[i + 1]], 2);
        }
        offer(run(&|n| d[i + n] == d[i].wrapping_add(n as u8), 1), 3, [d[i], 0], 1);
        if let Some(k) = d.get(i..i + 4)
            && let Some(at) = seen.get(k)
        {
            for &p in at.iter().rev().take(300) {
                if p < 0x1_0000 {
                    offer(run(&|n| p + n < i && d[p + n] == d[i + n], 1), 4, [p as u8, (p >> 8) as u8], 2);
                }
            }
        }
        let (gain, n, cmd, arg, args) = best;
        if gain > 0 {
            flush(&mut out, lit, i);
            command(&mut out, cmd, n);
            out.extend_from_slice(&arg[..args]);
        }
        for p in i..i + n {
            if let Some(k) = d.get(p..p + 4) {
                seen.entry(k.try_into().unwrap()).or_default().push(p);
            }
        }
        i += n;
        if gain > 0 {
            lit = i;
        }
    }
    flush(&mut out, lit, d.len());
    out.push(0xff);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut x = 12345u32;
        let mut noise = |m: u32| {
            x = x.wrapping_mul(1103515245).wrapping_add(12345);
            (x >> 16) % m
        };
        for size in [0usize, 1, 2, 3, 255, 256, 257, 5000, 16384] {
            for kinds in [1, 2, 5, 256] {
                let mut d = Vec::new();
                while d.len() < size {
                    let b = noise(kinds) as u8;
                    d.extend(std::iter::repeat_n(b, noise(700) as usize % 40 + 1));
                }
                d.truncate(size);
                assert_eq!(decompress(&compress(&d), 0).unwrap().0, d);
            }
        }
        assert_eq!(decompress(&compress(&[7; 16384]), 0).unwrap().0, vec![7; 16384]);
    }
}
