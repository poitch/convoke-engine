//! Text that repeats itself, written small. What the four players of a game were last shown is mostly
//! the same table four times over.
//!
//! It is a row of pairs: some bytes as they are, then so many bytes again from so far back.

const LEAST: usize = 6;
/// How many places are remembered at most, as a power of two.
const BITS: u32 = 15;

/// Writes a number in as few bytes as it needs, the way Protocol Buffers do.
pub fn num(out: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}
/// Reads one from the front of these bytes.
pub fn take(b: &mut &[u8]) -> u64 {
    let (mut n, mut at) = (0, 0);
    loop {
        let x = b[0];
        *b = &b[1..];
        n |= (x as u64 & 127) << at;
        at += 7;
        if x < 128 {
            return n;
        }
    }
}

/// Puts these bytes behind the others, so that `parts` can tell them apart again.
pub fn put(all: &mut Vec<u8>, part: &[u8]) {
    all.extend((part.len() as u32).to_le_bytes());
    all.extend(part);
}
pub fn parts(mut b: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let (n, rest) = b.split_first_chunk::<4>()?;
        let part;
        (part, b) = rest.split_at(u32::from_le_bytes(*n) as usize);
        Some(part)
    })
}

pub fn squash(b: &[u8]) -> Box<[u8]> {
    let mut out = vec![];
    num(&mut out, b.len() as u64);
    // Where the bytes that begin like these were last seen, and one, in about as many places as there are bytes.
    let bits = b.len().next_power_of_two().ilog2().clamp(6, BITS);
    let mut last = vec![0u32; 1 << bits];
    let (mut done, mut i) = (0, 0);
    while i + 8 <= b.len() {
        let x = u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) << (64 - 8 * LEAST);
        let was = std::mem::replace(&mut last[(x.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - bits)) as usize], i as u32 + 1) as usize;
        if was == 0 || b[was - 1..was - 1 + LEAST] != b[i..i + LEAST] {
            // The longer nothing is found, the bigger the steps.
            i += 1 + (i - done) / 64;
            continue;
        }
        let from = was - 1;
        let n = LEAST + b[i + LEAST..].iter().zip(&b[from + LEAST..]).take_while(|(x, y)| x == y).count();
        num(&mut out, (i - done) as u64);
        out.extend(&b[done..i]);
        num(&mut out, n as u64);
        num(&mut out, (i - from) as u64);
        i += n;
        done = i;
    }
    num(&mut out, (b.len() - done) as u64);
    out.extend(&b[done..]);
    out.into()
}

pub fn unsquash(mut b: &[u8]) -> Vec<u8> {
    let b = &mut b;
    let len = take(b) as usize;
    let mut out = Vec::with_capacity(len);
    loop {
        let n = take(b) as usize;
        out.extend(&b[..n]);
        *b = &b[n..];
        if out.len() >= len {
            return out;
        }
        let (n, back) = (take(b) as usize, take(b) as usize);
        let from = out.len() - back;
        if back >= n {
            out.extend_from_within(from..from + n);
        } else {
            // It runs into what it is itself writing.
            (from..from + n).for_each(|i| out.push(out[i]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_as_it_was() {
        let mut rng = crate::vm::value::Heap::default();
        let words = ["\"name\":\"Island\",", "{\"id\":", "é", "a", "", "0000000000000", "\"tapped\":false,"];
        for size in [0, 1, 5, 6, 7, 8, 9, 13, 14, 15, 100, 5000] {
            for many in [1, 3, words.len() as u64, 200] {
                let mut b: Vec<u8> = vec![];
                while b.len() < size {
                    match words.get((rng.random() % many) as usize) {
                        Some(w) => b.extend(w.as_bytes()),
                        None => b.push(rng.random() as u8),
                    }
                    if many == 1 && size < 20 {
                        b.push(b'x');
                    }
                }
                b.truncate(size);
                assert_eq!(unsquash(&squash(&b)), b, "{size} {many}");
            }
        }
        let same = vec![7u8; 100_000];
        assert!(squash(&same).len() < 20);
        assert_eq!(unsquash(&squash(&same)), same);
    }

    #[test]
    fn parts_are_told_apart() {
        for all in [vec![], vec![vec![]], vec![vec![1, 0, 0, 0], vec![], vec![9; 300], vec![], vec![]]] {
            let mut b = vec![];
            all.iter().for_each(|x: &Vec<u8>| put(&mut b, x));
            assert_eq!(parts(&b).collect::<Vec<_>>(), all);
        }
    }
}
