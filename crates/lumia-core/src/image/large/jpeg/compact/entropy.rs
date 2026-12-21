// Common photographic DC tables fit in a small direct lookup. Longer
// canonical codes and scans with restart markers fall back to jpeg-decoder.
const LOOKUP_BITS: u8 = 12;
const SLOTS: usize = 1 << LOOKUP_BITS;

pub(super) struct Table(Box<[(u8, u8)]>);

impl Table {
    pub(super) fn new(counts: &[u8], symbols: &[u8]) -> Option<Self> {
        let mut lookup = vec![(0, 0); SLOTS].into_boxed_slice();
        let mut symbols = symbols.iter();
        let mut start = 0;
        for (length, &count) in (1u8..).zip(counts) {
            for _ in 0..count {
                let size = *symbols.next()?;
                if length > LOOKUP_BITS || size > 11 {
                    return None;
                }
                let end = start + (SLOTS >> length);
                lookup.get_mut(start..end)?.fill((length, size));
                start = end;
            }
        }
        (start > 0 && start < SLOTS).then_some(Self(lookup))
    }
}

pub(super) fn scan<'a>(data: &mut &'a [u8]) -> Option<&'a [u8]> {
    let mut pos = 0;
    loop {
        pos += data.get(pos..)?.iter().position(|&b| b == 0xff)?;
        if data.get(pos + 1)? != &0 {
            let (scan, remaining) = data.split_at(pos);
            *data = remaining;
            return Some(scan);
        }
        pos += 2;
    }
}

pub(super) struct Bits<'a> {
    remaining: &'a [u8],
    word: u32,
    available: u8,
}

impl<'a> Bits<'a> {
    pub(super) fn new(remaining: &'a [u8]) -> Self {
        Self {
            remaining,
            word: 0,
            available: 0,
        }
    }

    fn fill(&mut self) {
        while self.available <= 24 {
            let Some((&byte, tail)) = self.remaining.split_first() else {
                break;
            };
            // scan() already verified every 0xff is followed by a stuffed 0.
            self.remaining = &tail[usize::from(byte == 0xff)..];
            self.word |= u32::from(byte) << (24 - self.available);
            self.available += 8;
        }
    }

    pub(super) fn read(&mut self, n: u8) -> Option<i32> {
        if self.available < n {
            self.fill();
        }
        self.available = self.available.checked_sub(n)?;
        let value = self.word >> (32 - n);
        self.word <<= n;
        Some(value as i32)
    }

    pub(super) fn difference(&mut self, table: &Table) -> Option<i32> {
        if self.available < LOOKUP_BITS {
            self.fill();
        }
        let prefix = self.word >> (32 - LOOKUP_BITS);
        let (length, size) = table.0[prefix as usize];
        if length == 0 {
            return None;
        }
        self.available = self.available.checked_sub(length)?;
        self.word <<= length;
        if size == 0 {
            return Some(0);
        }
        let magnitude = self.read(size)?;
        Some(if magnitude < 1 << (size - 1) {
            magnitude + 1 - (1 << size)
        } else {
            magnitude
        })
    }

    pub(super) fn finished(&self) -> bool {
        self.remaining.is_empty() && self.available < 8
    }
}
