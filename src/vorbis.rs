//! Reads Ogg Vorbis files, as in the Vorbis I specification <https://xiph.org/vorbis/doc/Vorbis_I_spec.html>.
//! Files with the old "floor 0" are not read here. No encoder has made them since 2001 or so
use crate::decode::Audio;
use std::f64::consts::PI;

/// Bits, least significant first
struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
}
impl Bits<'_> {
    /// The next 32 bits or more. 0 past the end
    fn peek(&self) -> u64 {
        let i = self.pos >> 3;
        let w = match self.b.get(i..i + 8) {
            Some(x) => u64::from_le_bytes(x.try_into().unwrap()),
            None => (0..8).rev().fold(0, |w, k| w << 8 | self.b.get(i + k).copied().unwrap_or(0) as u64),
        };
        w >> (self.pos & 7)
    }
    fn get(&mut self, n: usize) -> Option<usize> {
        let v = self.peek() & ((1u64 << n) - 1);
        self.pos += n;
        (self.pos <= self.b.len() * 8).then_some(v as usize)
    }
    fn flag(&mut self) -> Option<bool> {
        self.get(1).map(|x| x == 1)
    }
}
/// How many bits it takes to write x
fn bit_length(x: usize) -> usize {
    (usize::BITS - x.leading_zeros()) as usize
}

const FAST: usize = 10;
/// A set of codes, and the numbers they stand for
struct Codebook {
    dims: usize,
    /// For the next 10 bits: length << 24 | entry, or where to go on in `tree` (length 0)
    fast: Vec<u32>,
    /// Pairs: the next pair for a 0 and a 1 bit. Entries have the top bit set
    tree: Vec<[u32; 2]>,
    values: Vec<f32>,
}
const LEAF: u32 = 1 << 31;
const NOTHING: u32 = u32::MAX;
fn codebook(bs: &mut Bits, room: &mut usize) -> Option<Codebook> {
    if bs.get(24)? != 0x564342 {
        return None;
    }
    let (dims, entries) = (bs.get(16)?, bs.get(24)?);
    // no real file comes near this. It keeps damaged ones from using up the memory
    *room = room.checked_sub(entries)?;
    let mut lengths = vec![0u8; entries];
    if bs.flag()? {
        let (mut at, mut length) = (0, bs.get(5)? + 1);
        while at < entries {
            let n = bs.get(bit_length(entries - at))?;
            lengths.get_mut(at..at + n)?.fill(length as u8);
            at += n;
            length += 1;
            if length > 33 {
                return None;
            }
        }
    } else {
        let sparse = bs.flag()?;
        for l in &mut lengths {
            if !sparse || bs.flag()? {
                *l = bs.get(5)? as u8 + 1
            }
        }
    }
    if lengths.iter().any(|x| *x > 32) {
        return None;
    }
    // each entry gets the lowest free code of its length (this follows stb_vorbis, which is in the public domain). free[n] is a free code with n bits, kept at the top of the number
    let (mut free, mut tree) = ([0u32; 33], vec![[NOTHING; 2]]);
    let used = lengths.iter().filter(|x| **x > 0).count();
    let mut first = true;
    for (entry, l) in lengths.iter().enumerate().filter(|x| *x.1 > 0) {
        let l = *l as usize;
        let code = if first {
            (1..=l).for_each(|i| free[i] = 1 << (32 - i));
            first = false;
            0
        } else {
            let from = (1..=l).rev().find(|i| free[*i] != 0)?;
            let code = std::mem::take(&mut free[from]);
            (from + 1..=l).for_each(|i| free[i] = code | 1 << (32 - i));
            code
        };
        let mut at = 0;
        for i in 0..l {
            let bit = (code >> (31 - i) & 1) as usize;
            if i + 1 == l {
                tree[at][bit] = LEAF | entry as u32
            } else {
                if tree[at][bit] == NOTHING {
                    tree[at][bit] = tree.len() as u32;
                    tree.push([NOTHING; 2])
                }
                at = tree[at][bit] as usize
            }
        }
    }
    if used == 1 {
        tree[0] = [tree[0][0]; 2] // the only entry, whichever bit comes
    }
    let fast = (0..1u32 << FAST).map(|bits| {
        let mut at = 0;
        for i in 0..FAST {
            let next = tree[at as usize][(bits >> i & 1) as usize];
            if next == NOTHING {
                return NOTHING;
            }
            if next & LEAF != 0 {
                return (i as u32 + 1) << 24 | (next & !LEAF);
            }
            at = next
        }
        at
    });
    let fast = fast.collect();
    let kind = bs.get(4)?;
    let mut values = vec![];
    if kind > 0 {
        if kind > 2 || dims == 0 {
            return None;
        }
        let mut float = || {
            let x = bs.get(32)?;
            let v = (x & 0x1fffff) as f64 * f64::powi(2.0, (x >> 21 & 0x3ff) as i32 - 788);
            Some(if x >> 31 == 1 { -v } else { v } as f32)
        };
        let (low, step) = (float()?, float()?);
        let (bits, running) = (bs.get(4)? + 1, bs.flag()?);
        let n = if kind == 1 {
            // the largest n with n^dims <= entries
            let fits = |n: usize| (0..dims).try_fold(1usize, |a, _| a.checked_mul(n).filter(|a| *a <= entries)).is_some();
            (1..=entries).take_while(|n| fits(*n)).last()?
        } else {
            entries.checked_mul(dims)?
        };
        *room = room.checked_sub(entries.checked_mul(dims)?)?;
        let mut m = vec![];
        for _ in 0..n {
            m.push(bs.get(bits)? as f32)
        }
        for e in 0..entries {
            let (mut last, mut divide) = (0.0, 1usize);
            for d in 0..dims {
                let k = if kind == 1 { e / divide % n } else { e * dims + d };
                let v = m[k] * step + low + last;
                if running {
                    last = v
                }
                values.push(v);
                divide = divide.saturating_mul(n)
            }
        }
    }
    Some(Codebook { dims, fast, tree, values })
}
impl Codebook {
    fn entry(&self, bs: &mut Bits) -> Option<usize> {
        let mut w = bs.peek();
        let x = self.fast[(w & ((1 << FAST) - 1)) as usize];
        if x == NOTHING {
            return None;
        }
        let mut at = x;
        if x >> 24 > 0 {
            bs.pos += (x >> 24) as usize;
            at = x & 0xffffff
        } else {
            w >>= FAST;
            bs.pos += FAST;
            loop {
                at = self.tree[at as usize][(w & 1) as usize];
                w >>= 1;
                bs.pos += 1;
                if at == NOTHING {
                    return None;
                }
                if at & LEAF != 0 {
                    at &= !LEAF;
                    break;
                }
            }
        }
        (bs.pos <= bs.b.len() * 8).then_some(at as usize)
    }
    fn vector(&self, bs: &mut Bits) -> Option<&[f32]> {
        let e = self.entry(bs)?;
        self.values.get(e * self.dims..(e + 1) * self.dims)
    }
}

/// The rough shape of the spectrum, as a line through a few points
struct Floor {
    parts: Vec<usize>,
    classes: Vec<FloorClass>,
    multiplier: usize,
    x: Vec<usize>,
    /// The points from left to right, and for each point the nearest earlier ones on both sides
    order: Vec<usize>,
    sides: Vec<[usize; 2]>,
}
struct FloorClass {
    dims: usize,
    bits: usize,
    master: usize,
    books: Vec<Option<usize>>,
}
fn floor(bs: &mut Bits, books: usize) -> Option<Floor> {
    if bs.get(16)? != 1 {
        return None;
    }
    let mut parts = vec![];
    for _ in 0..bs.get(5)? {
        parts.push(bs.get(4)?)
    }
    let mut classes = vec![];
    for _ in 0..parts.iter().max().map_or(0, |x| x + 1) {
        let (dims, bits) = (bs.get(3)? + 1, bs.get(2)?);
        let master = if bits > 0 { bs.get(8)? } else { 0 };
        let mut b = vec![];
        for _ in 0..1 << bits {
            b.push(bs.get(8)?.checked_sub(1))
        }
        if master >= books || b.iter().flatten().any(|x| *x >= books) {
            return None;
        }
        classes.push(FloorClass { dims, bits, master, books: b })
    }
    let (multiplier, range_bits) = (bs.get(2)? + 1, bs.get(4)?);
    let mut x = vec![0, 1 << range_bits];
    for p in &parts {
        for _ in 0..classes[*p].dims {
            x.push(bs.get(range_bits)?)
        }
    }
    if x.len() > 65 {
        return None;
    }
    let mut order: Vec<usize> = (0..x.len()).collect();
    order.sort_by_key(|i| x[*i]);
    if order.windows(2).any(|w| x[w[0]] == x[w[1]]) {
        return None;
    }
    let near = |i: usize| {
        let low = (0..i).filter(|j| x[*j] < x[i]).max_by_key(|j| x[*j]).unwrap_or(0);
        let high = (0..i).filter(|j| x[*j] > x[i]).min_by_key(|j| x[*j]).unwrap_or(1);
        [low, high]
    };
    let sides = (0..x.len()).map(near).collect();
    Some(Floor { parts, classes, multiplier, x, order, sides })
}
impl Floor {
    /// Height of each point, with whether it is used. None if this channel is silent
    fn read(&self, bs: &mut Bits, books: &[Codebook]) -> Option<Vec<(i32, bool)>> {
        if !bs.flag()? {
            return None;
        }
        let range = [256, 128, 86, 64][self.multiplier - 1];
        let mut y = vec![0; 2];
        for y in &mut y {
            *y = bs.get(bit_length(range - 1))? as i32
        }
        for p in &self.parts {
            let c = &self.classes[*p];
            let mut v = if c.bits > 0 { books[c.master].entry(bs)? } else { 0 };
            for _ in 0..c.dims {
                y.push(match c.books[v & ((1 << c.bits) - 1)] {
                    Some(b) => books[b].entry(bs)? as i32,
                    None => 0,
                });
                v >>= c.bits
            }
        }
        // from the third point on, the values are differences from a line between the neighbours
        let range = range as i32;
        let mut o = vec![(y[0], true), (y[1], true)];
        for i in 2..y.len() {
            let [a, b] = self.sides[i];
            let guess = point_on_line(self.x[a] as i32, o[a].0, self.x[b] as i32, o[b].0, self.x[i] as i32);
            let (v, high, low) = (y[i], range - guess, guess);
            if v == 0 {
                o.push((guess, false));
                continue;
            }
            (o[a].1, o[b].1) = (true, true);
            let new = if v >= 2 * high.min(low) {
                if high > low { v - low + guess } else { guess - v + high - 1 }
            } else if v & 1 == 1 {
                guess - (v + 1) / 2
            } else {
                guess + v / 2
            };
            o.push((new.clamp(0, range - 1), true))
        }
        Some(o)
    }
    /// Multiplies the spectrum by the shape
    fn apply(&self, points: &[(i32, bool)], x: &mut [f32], loudness: &[f32; 256]) {
        let height = |i: usize| points[i].0 * self.multiplier as i32;
        let (mut x0, mut y0) = (0, height(0));
        for i in self.order[1..].iter().filter(|i| points[**i].1) {
            let (x1, y1) = (self.x[*i] as i32, height(*i));
            line(x0, y0, x1, y1, x, loudness);
            (x0, y0) = (x1, y1)
        }
        let k = loudness[y0.clamp(0, 255) as usize];
        x.iter_mut().skip(x0 as usize).for_each(|x| *x *= k)
    }
}
fn point_on_line(x0: i32, y0: i32, x1: i32, y1: i32, x: i32) -> i32 {
    let d = (y1 - y0).abs() * (x - x0) / (x1 - x0);
    if y1 < y0 { y0 - d } else { y0 + d }
}
/// A line in whole steps, exactly as the specification draws it
fn line(x0: i32, y0: i32, x1: i32, y1: i32, out: &mut [f32], loudness: &[f32; 256]) {
    let (dy, dx) = (y1 - y0, x1 - x0);
    let base = dy / dx;
    let rest = dy.abs() - base.abs() * dx;
    let (mut y, mut error) = (y0, 0);
    for x in out.iter_mut().take(x1 as usize).skip(x0 as usize) {
        *x *= loudness[y.clamp(0, 255) as usize];
        error += rest;
        y += base;
        if error >= dx {
            error -= dx;
            y += if dy < 0 { -1 } else { 1 }
        }
    }
}

/// The fine detail of the spectrum
struct Residue {
    kind: usize,
    begin: usize,
    end: usize,
    size: usize,
    classes: usize,
    class_book: usize,
    books: Vec<[Option<usize>; 8]>,
}
fn residue(bs: &mut Bits, books: &[Codebook]) -> Option<Residue> {
    let kind = bs.get(16)?;
    let (begin, end, size) = (bs.get(24)?, bs.get(24)?, bs.get(24)? + 1);
    let (classes, class_book) = (bs.get(6)? + 1, bs.get(8)?);
    let mut stages = vec![];
    for _ in 0..classes {
        let low = bs.get(3)?;
        stages.push(low | if bs.flag()? { bs.get(5)? << 3 } else { 0 })
    }
    let mut r = vec![];
    for s in stages {
        let mut b = [None; 8];
        for (i, b) in b.iter_mut().enumerate().filter(|x| s >> x.0 & 1 == 1) {
            let k = bs.get(8)?;
            if books.get(k)?.values.is_empty() || i > 7 {
                return None;
            }
            *b = Some(k)
        }
        r.push(b)
    }
    let ok = kind < 3 && begin <= end && books.get(class_book)?.dims > 0;
    ok.then_some(Residue { kind, begin, end, size, classes, class_book, books: r })
}
impl Residue {
    /// Adds to the channels in x. Stops at the end of the packet, which is not an error
    fn read(&self, bs: &mut Bits, books: &[Codebook], x: &mut [Vec<f32>], used: &[bool]) -> Option<()> {
        let half = x.first()?.len();
        if self.kind == 2 {
            // all channels in one, taking turns
            if !used.contains(&true) {
                return Some(());
            }
            let n = x.len();
            let mut all = vec![vec![0.0; half * n]];
            let done = self.read_parts(bs, books, &mut all, &[true]);
            for (c, x) in x.iter_mut().enumerate() {
                x.iter_mut().zip(all[0].iter().skip(c).step_by(n)).for_each(|(x, a)| *x = *a)
            }
            return done;
        }
        self.read_parts(bs, books, x, used)
    }
    fn read_parts(&self, bs: &mut Bits, books: &[Codebook], x: &mut [Vec<f32>], used: &[bool]) -> Option<()> {
        let n = x[0].len();
        let (begin, end) = (self.begin.min(n), self.end.min(n));
        let parts = (end - begin) / self.size;
        let book = &books[self.class_book];
        let mut class = vec![vec![0u8; parts + book.dims]; x.len()];
        for stage in 0..8 {
            let mut p = 0;
            while p < parts {
                if stage == 0 {
                    for (class, _) in class.iter_mut().zip(used).filter(|x| *x.1) {
                        let mut v = book.entry(bs)?;
                        for c in class[p..p + book.dims].iter_mut().rev() {
                            *c = (v % self.classes) as u8;
                            v /= self.classes
                        }
                    }
                }
                for p in p..(p + book.dims).min(parts) {
                    for (c, x) in x.iter_mut().enumerate().filter(|x| used[x.0]) {
                        let Some(b) = self.books[class[c][p] as usize][stage] else { continue };
                        let b = &books[b];
                        let x = &mut x[begin + p * self.size..begin + (p + 1) * self.size];
                        if self.kind == 0 {
                            let step = self.size / b.dims;
                            for i in 0..step {
                                b.vector(bs)?.iter().enumerate().for_each(|(k, v)| x[i + k * step] += v)
                            }
                        } else {
                            for x in x.chunks_mut(b.dims) {
                                x.iter_mut().zip(b.vector(bs)?).for_each(|(x, v)| *x += v)
                            }
                        }
                    }
                }
                p += book.dims
            }
        }
        Some(())
    }
}

/// Turns a spectrum of n/2 values into n samples, with a fast Fourier transform of n/4 points
struct Mdct {
    twiddle: Vec<[f32; 2]>,
    roots: Vec<[f32; 2]>,
    window: Vec<f32>,
}
impl Mdct {
    fn new(n: usize) -> Mdct {
        let (half, quarter) = (n / 2, n / 4);
        let angle = |a: f64| [a.cos() as f32, a.sin() as f32];
        Mdct {
            twiddle: (0..quarter).map(|k| angle(-PI * (8 * k + 1) as f64 / (8 * half) as f64)).collect(),
            roots: (0..quarter / 2).map(|k| angle(-2.0 * PI * k as f64 / quarter as f64)).collect(),
            window: (0..half).map(|i| (PI / 2.0 * ((i as f64 + 0.5) / n as f64 * PI).sin().powi(2)).sin() as f32).collect(),
        }
    }
    fn inverse(&self, x: &[f32]) -> Vec<f32> {
        let half = x.len();
        let n = half / 2;
        let times = |a: [f32; 2], b: [f32; 2]| [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]];
        let mut z = vec![[0.0; 2]; n];
        let shift = usize::BITS - n.trailing_zeros();
        for k in 0..n {
            z[k.reverse_bits() >> shift] = times([x[2 * k], x[half - 1 - 2 * k]], self.twiddle[k])
        }
        let mut size = 1;
        while size < n {
            for z in z.chunks_exact_mut(size * 2) {
                let (a, b) = z.split_at_mut(size);
                for ((a, b), w) in a.iter_mut().zip(b).zip(self.roots.iter().step_by(n / 2 / size)) {
                    let t = times(*b, *w);
                    *b = [a[0] - t[0], a[1] - t[1]];
                    *a = [a[0] + t[0], a[1] + t[1]]
                }
            }
            size *= 2
        }
        let mut c = vec![0.0; half];
        for (k, z) in z.iter().enumerate() {
            let t = times(*z, self.twiddle[k]);
            c[2 * k] = t[0];
            c[half - 1 - 2 * k] = -t[1]
        }
        // unfold: the second half forward, all of it backward, then the first half forward
        let (first, second) = c.split_at(n);
        second.iter().copied().chain(c.iter().rev().map(|x| -x)).chain(first.iter().map(|x| -x)).collect()
    }
}

struct Mapping {
    pairs: Vec<[usize; 2]>,
    part_of: Vec<usize>,
    /// The floor and the residue of each part
    parts: Vec<[usize; 2]>,
}
struct Setup {
    books: Vec<Codebook>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    /// Long block or not, and the mapping
    modes: Vec<(bool, usize)>,
}
fn setup(b: &[u8], channels: usize) -> Option<Setup> {
    let mut bs = Bits { b: b.strip_prefix(b"\x05vorbis")?, pos: 0 };
    let bs = &mut bs;
    let (mut books, mut room) = (vec![], 1 << 22);
    for _ in 0..=bs.get(8)? {
        books.push(codebook(bs, &mut room)?)
    }
    for _ in 0..=bs.get(6)? {
        bs.get(16)?;
    }
    let mut floors = vec![];
    for _ in 0..=bs.get(6)? {
        floors.push(floor(bs, books.len())?)
    }
    let mut residues = vec![];
    for _ in 0..=bs.get(6)? {
        residues.push(residue(bs, &books)?)
    }
    let mut mappings = vec![];
    for _ in 0..=bs.get(6)? {
        if bs.get(16)? != 0 {
            return None;
        }
        let count = if bs.flag()? { bs.get(4)? + 1 } else { 1 };
        let mut pairs = vec![];
        if bs.flag()? {
            let bits = bit_length(channels - 1);
            for _ in 0..=bs.get(8)? {
                let p = [bs.get(bits)?, bs.get(bits)?];
                if p[0] == p[1] || p[0].max(p[1]) >= channels {
                    return None;
                }
                pairs.push(p)
            }
        }
        if bs.get(2)? != 0 {
            return None;
        }
        let mut part_of = vec![0; channels];
        if count > 1 {
            for p in &mut part_of {
                *p = bs.get(4)?;
                if *p >= count {
                    return None;
                }
            }
        }
        let mut parts = vec![];
        for _ in 0..count {
            bs.get(8)?;
            let p = [bs.get(8)?, bs.get(8)?];
            if p[0] >= floors.len() || p[1] >= residues.len() {
                return None;
            }
            parts.push(p)
        }
        mappings.push(Mapping { pairs, part_of, parts })
    }
    let mut modes = vec![];
    for _ in 0..=bs.get(6)? {
        let long = bs.flag()?;
        bs.get(32)?;
        modes.push((long, bs.get(8)?));
        if modes.last()?.1 >= mappings.len() {
            return None;
        }
    }
    bs.flag()?.then_some(Setup { books, floors, residues, mappings, modes })
}

/// Puts the packets of the first Vorbis stream back together. With each one comes the position its page gives, if it is the last to end there
fn packets(b: &[u8]) -> Vec<(Vec<u8>, Option<i64>)> {
    let (mut i, mut stream, mut open) = (0, None, vec![]);
    let mut o: Vec<(Vec<u8>, Option<i64>)> = vec![];
    while let Some(h) = b.get(i..i + 27) {
        if &h[..4] != b"OggS" {
            // damaged: look for the next page
            open.clear();
            match b[i + 1..].windows(4).position(|x| x == b"OggS") {
                Some(k) => i += k + 1,
                None => break,
            }
            continue;
        }
        let Some(sizes) = b.get(i + 27..i + 27 + h[26] as usize) else { break };
        let serial = &h[14..18];
        let mut at = i + 27 + sizes.len();
        if stream.is_none() && b.get(at..).is_some_and(|x| x.starts_with(b"\x01vorbis")) {
            stream = Some(serial)
        }
        let ours = stream == Some(serial);
        if ours && h[5] & 1 == 0 {
            open.clear()
        }
        // a page can go on with a packet whose start is lost
        let mut lost = h[5] & 1 == 1 && open.is_empty();
        let before = o.len();
        for s in sizes {
            let end = (at + *s as usize).min(b.len());
            if ours {
                open.extend_from_slice(&b[at.min(end)..end]);
                if *s < 255 {
                    let p = std::mem::take(&mut open);
                    if !std::mem::take(&mut lost) {
                        o.push((p, None))
                    }
                }
            }
            at = end
        }
        if ours && o.len() > before {
            o.last_mut().unwrap().1 = Some(i64::from_le_bytes(h[6..14].try_into().unwrap())).filter(|x| *x >= 0)
        }
        i = at
    }
    o
}
pub fn read(b: &[u8]) -> Option<Audio> {
    let packets = packets(b);
    let h = &packets.first()?.0;
    if h.len() < 30 || !h.starts_with(b"\x01vorbis\0\0\0\0") {
        return None;
    }
    let (channels, rate) = (h[11] as usize, u32::from_le_bytes(h[12..16].try_into().unwrap()));
    let sizes = [1usize << (h[28] & 15), 1 << (h[28] >> 4)];
    if channels == 0 || sizes[0] < 64 || sizes[1] > 8192 || sizes[0] > sizes[1] {
        return None;
    }
    let s = setup(&packets.get(2)?.0, channels)?;
    let mdct = sizes.map(Mdct::new);
    // from -140 dB up to 0 dB
    let loudness: [f32; 256] = std::array::from_fn(|i| (1.0649863e-07f64.ln() * (255 - i) as f64 / 255.0).exp() as f32);
    let mut o: Vec<Vec<f32>> = vec![vec![]; channels];
    let mut earlier: Option<(Vec<Vec<f32>>, usize)> = None;
    let (mut skip, mut end, mut checked) = (0, usize::MAX, false);
    for (p, position) in &packets[3..] {
        if o[0].len() > crate::decode::LONGEST / channels {
            break;
        }
        let Some((now, size)) = block(p, &s, &sizes, &mdct, channels, &loudness) else { continue };
        if let Some((before, size0)) = &earlier {
            // the end of the last block fades into the start of this one, over half of the smaller block
            let overlap = size.min(*size0) / 2;
            let window = &mdct[(overlap * 2 != sizes[0]) as usize].window;
            for ((o, a), b) in o.iter_mut().zip(before).zip(&now) {
                let (a, b) = (&a[size0 / 2..], &b[..size / 2]);
                let (lead, start) = ((size0 / 2 - overlap) / 2, (size / 2 - overlap) / 2);
                o.extend_from_slice(&a[..lead]);
                o.extend((0..overlap).map(|i| a[lead + i] * window[overlap - 1 - i] + b[start + i] * window[i]));
                o.extend_from_slice(&b[start + overlap..])
            }
        }
        earlier = Some((now, size));
        if let Some(x) = position {
            let n = o[0].len();
            // a first page that counts fewer samples than there are means the start is cut
            if !checked && n > 0 {
                checked = true;
                if (*x as usize) < n && packets.last()?.1 != Some(*x) {
                    skip = n - *x as usize
                }
            }
            end = (*x as usize).saturating_add(skip)
        }
    }
    let end = if end < o[0].len() { end } else { o[0].len() };
    let start = skip.min(end);
    Some(Audio { rate, ch: reorder(o).into_iter().map(|x| x[start..end].to_vec()).collect() })
}
/// Vorbis has its own channel order. This gives the one WAV files use
fn reorder(mut o: Vec<Vec<f32>>) -> Vec<Vec<f32>> {
    let order: &[usize] = match o.len() {
        3 => &[0, 2, 1],
        5 => &[0, 2, 1, 3, 4],
        6 => &[0, 2, 1, 5, 3, 4],
        7 => &[0, 2, 1, 6, 5, 3, 4],
        8 => &[0, 2, 1, 7, 5, 6, 3, 4],
        _ => return o,
    };
    order.iter().map(|i| std::mem::take(&mut o[*i])).collect()
}
fn block(
    p: &[u8],
    s: &Setup,
    sizes: &[usize; 2],
    mdct: &[Mdct; 2],
    channels: usize,
    loudness: &[f32; 256],
) -> Option<(Vec<Vec<f32>>, usize)> {
    let mut bs = Bits { b: p, pos: 0 };
    if bs.flag()? {
        return None;
    }
    let (long, mapping) = *s.modes.get(bs.get(bit_length(s.modes.len() - 1))?)?;
    if long {
        bs.get(2)?; // the sizes of the neighbours, which are known here anyway
    }
    let (m, size) = (&s.mappings[mapping], sizes[long as usize]);
    let points: Vec<_> = (0..channels).map(|c| s.floors[m.parts[m.part_of[c]][0]].read(&mut bs, &s.books)).collect();
    let mut used: Vec<bool> = points.iter().map(|x| x.is_some()).collect();
    for [a, b] in &m.pairs {
        let u = used[*a] || used[*b];
        (used[*a], used[*b]) = (u, u)
    }
    let mut x = vec![vec![0.0f32; size / 2]; channels];
    for (i, part) in m.parts.iter().enumerate() {
        let mine: Vec<usize> = (0..channels).filter(|c| m.part_of[*c] == i).collect();
        if mine.is_empty() {
            continue;
        }
        let mut t: Vec<Vec<f32>> = mine.iter().map(|c| std::mem::take(&mut x[*c])).collect();
        let done = s.residues[part[1]].read(&mut bs, &s.books, &mut t, &mine.iter().map(|c| used[*c]).collect::<Vec<_>>());
        mine.iter().zip(t).for_each(|(c, t)| x[*c] = t);
        if done.is_none() {
            break;
        }
    }
    // undo the pairing of channels: one holds the size, the other the difference
    for [a, b] in m.pairs.iter().rev() {
        for i in 0..size / 2 {
            let (l, d) = (x[*a][i], x[*b][i]);
            (x[*a][i], x[*b][i]) = match (l > 0.0, d > 0.0) {
                (true, true) => (l, l - d),
                (true, false) => (l + d, l),
                (false, true) => (l, l + d),
                (false, false) => (l - d, l),
            }
        }
    }
    let o = x.iter_mut().zip(&points).enumerate().map(|(c, (x, p))| {
        match p {
            Some(p) => s.floors[m.parts[m.part_of[c]][0]].apply(p, x, loudness),
            None => x.fill(0.0),
        }
        mdct[long as usize].inverse(x)
    });
    Some((o.collect(), size))
}
