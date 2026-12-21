//! A scan's entropy-coded bytes, read as bits.
//!
//! In a scan's data a byte of 0xFF is followed by a stuffed zero, which is dropped here, or is the start of a
//! marker, where the data stops.

use crate::error::{Error, Fault, damaged};

/// The bits of a scan's data from byte `start` of the file up to the next marker. `buffer` holds the next `held`
/// bits from its top, with zeros under them, and `next` is the first byte not yet in it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bits<'a> {
    file: &'a [u8],
    start: usize,
    next: usize,
    buffer: u64,
    held: u32,
}

/// The fewest bits `fill` leaves in the buffer while there are more: a Huffman code of 16 bits and a value of 15.
const ENOUGH: u32 = 31;

impl<'a> Bits<'a> {
    pub(crate) fn new(file: &'a [u8], start: usize) -> Self {
        Self {
            file,
            start,
            next: start,
            buffer: 0,
            held: 0,
        }
    }

    /// Takes bytes into the buffer until it holds at least `ENOUGH` bits, or all the data has left.
    #[inline]
    pub(crate) fn fill(&mut self) {
        if self.held >= ENOUGH {
            return;
        }
        if let Some(&eight) = self
            .file
            .get(self.next..)
            .and_then(|rest| rest.first_chunk::<8>())
        {
            let word = u64::from_be_bytes(eight);
            if !has_ff(word) {
                // as many whole bytes as there is room for, 4 to 7 of them
                let bytes = (63 - self.held) / 8;
                let kept = word >> (64 - 8 * bytes) << (64 - 8 * bytes);
                self.buffer |= kept >> self.held;
                self.held += 8 * bytes;
                self.next += bytes as usize;
                return;
            }
        }
        while self.held <= 56 {
            let Some((byte, length)) = data_byte(self.file, self.next) else {
                return;
            };
            self.buffer |= u64::from(byte) << (56 - self.held);
            self.held += 8;
            self.next += length;
        }
    }

    /// The next `count` bits, 1 to 16 of them, without taking them. Zeros stand for bits past the data's end,
    /// which `skip` then refuses to take.
    #[inline]
    pub(crate) fn peek(&self, count: u32) -> u32 {
        (self.buffer >> (64 - count)) as u32
    }

    /// Passes over `count` bits, at most `ENOUGH`.
    #[inline]
    pub(crate) fn skip(&mut self, count: u32) -> Result<(), Fault> {
        if count > self.held {
            return Err(Fault::Ended);
        }
        self.buffer <<= count;
        self.held -= count;
        Ok(())
    }

    /// Takes a value of `size` bits, 0 to 15, as the format stores a signed one: the upper half of the numbers
    /// `size` bits hold stand for themselves, and the lower half for the negatives.
    #[inline]
    pub(crate) fn value(&mut self, size: u32) -> Result<i16, Fault> {
        if size == 0 {
            return Ok(0);
        }
        let stored = self.peek(size);
        self.skip(size)?;
        Ok(signed(stored, size))
    }

    /// The byte offset of what follows the data, once its last block is read: up to seven bits of padding are
    /// passed over, and data after them is refused.
    pub(crate) fn finish(self) -> Result<usize, Error> {
        if self.held >= 8 || data_byte(self.file, self.next).is_some() {
            return Err(damaged(
                "a scan's data goes on after its last block",
                self.after_padding(),
            ));
        }
        Ok(self.next)
    }

    /// The error for a fault found in the data here.
    pub(crate) fn error(&self, fault: Fault) -> Error {
        let at = match fault {
            Fault::Ended => self.next,
            _ => self.at(),
        };
        damaged(fault.why(), at)
    }

    /// The byte offset of the next bit.
    fn at(&self) -> usize {
        self.offset(self.held.div_ceil(8))
    }

    /// The byte offset of the next whole byte.
    fn after_padding(&self) -> usize {
        self.offset(self.held / 8)
    }

    /// The byte offset of the data byte that is `back` before `next`. The buffer doesn't say how many of its bytes
    /// had a zero stuffed after them, so the data is walked from its start: only an error needs this.
    fn offset(&self, back: u32) -> usize {
        let starts = std::iter::successors(Some(self.start), |&at| {
            data_byte(self.file, at).map(|(_, length)| at + length)
        })
        .take_while(|&at| at < self.next);
        let count = starts.clone().count();
        let mut from = starts.skip(count.saturating_sub(back as usize));
        from.next().unwrap_or(self.next)
    }
}

/// The value `size` bits (1 to 15) store.
#[inline]
pub(crate) fn signed(stored: u32, size: u32) -> i16 {
    let least = if stored < 1 << (size - 1) {
        (1 << size) - 1
    } else {
        0
    };
    (stored as i32 - least) as i16
}

/// The byte of scan data at offset `at` and how many bytes of the file it takes, or `None` where the data stops.
fn data_byte(file: &[u8], at: usize) -> Option<(u8, usize)> {
    match file.get(at)? {
        0xFF if file.get(at + 1) == Some(&0) => Some((0xFF, 2)),
        0xFF => None,
        &byte => Some((byte, 1)),
    }
}

/// Whether any byte of a word is 0xFF.
fn has_ff(word: u64) -> bool {
    const LOW: u64 = 0x0101_0101_0101_0101;
    // the usual test for a zero byte, of the word's complement
    (!word).wrapping_sub(LOW) & word & (LOW << 7) != 0
}

/// The byte offset of the first marker after `at` that isn't a restart marker: past a scan's data, unread.
pub(crate) fn past(file: &[u8], at: usize) -> usize {
    let mut at = at;
    loop {
        match (data_byte(file, at), file.get(at + 1)) {
            (Some((_, length)), _) => at += length,
            (None, Some(0xD0..=0xD7)) => at += 2,
            (None, _) => return at.min(file.len()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bit of the data, read `size` at a time, until it ends.
    fn all(file: &[u8], size: u32) -> (Vec<u32>, Bits<'_>) {
        let mut bits = Bits::new(file, 0);
        let mut read = Vec::new();
        loop {
            bits.fill();
            let next = bits.peek(size);
            if bits.skip(size).is_err() {
                return (read, bits);
            }
            read.push(next);
        }
    }

    #[test]
    fn a_word_with_a_byte_of_ff_is_found() {
        assert!(!has_ff(0));
        assert!(!has_ff(0xFE7F_80FE_01FE_FEFE));
        for byte in 0..8 {
            assert!(has_ff(0xFF << (8 * byte)));
            assert!(has_ff(0xFEFE_FEFE_FEFE_FEFE | 1 << (8 * byte)));
        }
    }

    #[test]
    fn bits_are_read_with_the_stuffing_dropped() {
        // long enough for words with no 0xFF in them, and with one
        let data: Vec<u8> = (0..64u8)
            .map(|i| i.wrapping_mul(37))
            .chain([0xFF; 3])
            .chain(1..30)
            .collect();
        let stuffed: Vec<u8> = data
            .iter()
            .flat_map(|&byte| [byte, 0].into_iter().take(if byte == 0xFF { 2 } else { 1 }))
            .chain([0xFF, 0xD9])
            .collect();
        for size in 1..=16 {
            let expected: Vec<u32> = (0..data.len() as u32 * 8 / size)
                .map(|index| {
                    (index * size..(index + 1) * size).fold(0, |value, bit| {
                        value << 1 | u32::from(data[bit as usize / 8] >> (7 - bit % 8) & 1)
                    })
                })
                .collect();
            let (read, bits) = all(&stuffed, size);
            assert_eq!(read, expected, "{size} bits at a time");
            // up to seven bits over are padding
            let over = data.len() as u32 * 8 % size;
            assert_eq!(bits.finish().is_ok(), over < 8, "{over} bits over");
        }
    }

    #[test]
    fn the_data_stops_at_a_marker_and_at_the_files_end() {
        for file in [
            &[0xA5, 0xFF, 0xD0, 0x55][..],
            &[0xA5, 0xFF],
            &[0xA5],
            &[0xA5, 0xFF, 0xFF, 0],
        ] {
            let (read, bits) = all(file, 4);
            assert_eq!(read, [10, 5]);
            assert_eq!(
                bits.error(Fault::Ended).to_string(),
                format!("it is damaged: {} (byte 1)", Fault::Ended.why())
            );
        }
    }

    #[test]
    fn a_fault_is_placed_at_its_byte() {
        // the third byte of data is the fourth of the file, after a stuffed zero
        let file = [
            0x12, 0xFF, 0, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0, 0xFF, 0xD9,
        ];
        let mut bits = Bits::new(&file, 0);
        let placed: Vec<usize> = (0..18)
            .map(|_| {
                bits.fill();
                let at = bits.at();
                bits.skip(4).unwrap();
                at
            })
            .collect();
        assert_eq!(
            placed,
            [0, 0, 1, 1, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9]
        );
    }

    #[test]
    fn data_after_the_last_block_is_refused_and_padding_is_not() {
        let read = |file: &[u8], count: u32| {
            let mut bits = Bits::new(file, 0);
            bits.fill();
            bits.skip(count).unwrap();
            bits.finish().map_err(|error| error.to_string())
        };
        let file = [0xAA, 0xFF, 0, 0xFF, 0xD9];
        assert_eq!(read(&file, 9), Ok(3));
        assert_eq!(read(&file, 16), Ok(3));
        let after = |at| {
            Err(format!(
                "it is damaged: a scan's data goes on after its last block (byte {at})"
            ))
        };
        assert_eq!(read(&file, 8), after(1));
        assert_eq!(read(&file, 1), after(1));
        assert_eq!(read(&file, 0), after(0));
    }

    #[test]
    fn a_stored_value_is_signed_by_its_first_bit() {
        let of = |size: u32, stored: [u32; 2]| stored.map(|value| signed(value, size));
        assert_eq!(of(1, [0, 1]), [-1, 1]);
        assert_eq!(of(2, [0, 3]), [-3, 3]);
        assert_eq!(of(2, [1, 2]), [-2, 2]);
        assert_eq!(of(15, [0, 32_767]), [-32_767, 32_767]);
        assert_eq!(of(15, [16_383, 16_384]), [-16_384, 16_384]);
        assert_eq!(Bits::new(&[], 0).value(0), Ok(0));
    }

    #[test]
    fn a_scans_data_is_passed_over_with_its_restart_markers() {
        let file = [1, 0xFF, 0, 0xFF, 0xD3, 2, 3, 0xFF, 0xC4, 0, 2, 0xFF, 0xD9];
        assert_eq!(past(&file, 0), 7);
        assert_eq!(past(&file[..6], 0), 6);
        assert_eq!(past(&file[..4], 0), 3);
        assert_eq!(past(&[], 0), 0);
    }
}
