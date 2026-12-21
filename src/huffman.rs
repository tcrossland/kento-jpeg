//! Huffman codes: a table built for looking codes up, and symbols read through it.

use crate::bits::{Bits, signed};
use crate::error::Fault;
use crate::header::Huffman;

/// The longest code found in one lookup.
const SHORT: u32 = 9;

/// A Huffman table made ready to decode through.
#[derive(Debug, Clone)]
pub(crate) struct Table {
    /// For each `SHORT` bits the data may go on with: the code they start with, as its length times 256 plus its
    /// symbol, or 0 if it is longer than `SHORT`.
    short: [u16; 1 << SHORT],
    /// For each length to 16, the first 16 bits past the codes of that length and every shorter one, as a number.
    past: [u32; 17],
    /// For each length, what added to a code of that length gives its symbol's index.
    index: [i32; 17],
    symbols: Vec<u8>,
}

impl Table {
    /// The table a segment defined. `header` has checked that its codes fit their lengths and that there are as
    /// many symbols as codes.
    pub(crate) fn of(huffman: &Huffman) -> Self {
        let mut table = Self {
            short: [0; 1 << SHORT],
            past: [0; 17],
            index: [0; 17],
            symbols: huffman.symbols.clone(),
        };
        let (mut code, mut used) = (0u32, 0usize);
        for (length, &count) in (1u32..).zip(&huffman.counts) {
            let count = usize::from(count);
            table.index[length as usize] = used as i32 - code as i32;
            for &symbol in &huffman.symbols[used..used + count] {
                if length <= SHORT {
                    let room = SHORT - length;
                    let from = (code << room) as usize;
                    table.short[from..from + (1 << room)]
                        .fill((length as u16) << 8 | u16::from(symbol));
                }
                code += 1;
            }
            used += count;
            table.past[length as usize] = code << (16 - length);
            code <<= 1;
        }
        table
    }

    /// The next symbol. The buffer must have been filled.
    #[inline]
    pub(crate) fn symbol(&self, bits: &mut Bits<'_>) -> Result<u8, Fault> {
        let entry = self.short[bits.peek(SHORT) as usize];
        if entry != 0 {
            bits.skip(u32::from(entry >> 8))?;
            return Ok(entry as u8);
        }
        self.long(bits)
    }

    /// The next symbol, whose code is longer than `SHORT`, or none at all.
    fn long(&self, bits: &mut Bits<'_>) -> Result<u8, Fault> {
        let next = bits.peek(16);
        let length = (SHORT + 1..=16)
            .find(|&length| next < self.past[length as usize])
            .ok_or(Fault::NoCode)?;
        bits.skip(length)?;
        let code = (next >> (16 - length)) as i32;
        Ok(self.symbols[(code + self.index[length as usize]) as usize])
    }
}

/// A table for AC coefficients, with a second lookup that gives a short code and the value after it at once.
#[derive(Debug, Clone)]
pub(crate) struct AcTable {
    table: Table,
    /// For each `SHORT` bits the data may go on with: the coefficient they give, if its code and value both fit,
    /// as the value times 65,536, plus the zeros before it times 256, plus the bits it takes. Otherwise 0.
    whole: [i32; 1 << SHORT],
}

/// What an AC code stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ac {
    /// A coefficient that isn't 0, after a run of zeros.
    Value { zeros: usize, value: i16 },
    /// Sixteen zeros.
    Zeros,
    /// The rest of the block is zeros. The number, 0 to 14, is 0 in a sequential file. In a progressive one it says
    /// how many bits follow, which give how many blocks after this one end here too.
    End(u32),
}

impl AcTable {
    pub(crate) fn of(huffman: &Huffman) -> Self {
        let table = Table::of(huffman);
        let whole = std::array::from_fn(|bits| {
            let entry = u32::from(table.short[bits]);
            let (length, run, size) = (entry >> 8, entry >> 4 & 15, entry & 15);
            if size == 0 || length + size > SHORT {
                return 0;
            }
            let stored = bits as u32 >> (SHORT - length - size) & ((1 << size) - 1);
            i32::from(signed(stored, size)) << 16 | (run << 8 | (length + size)) as i32
        });
        Self { table, whole }
    }

    /// What the next code stands for, with its value read. The buffer must have been filled.
    // Always: with a plain `#[inline]` LLVM inlines it on aarch64 but leaves it a call for each coefficient in
    // wasm32, where sequential files took 7–9% longer to decode.
    #[inline(always)]
    pub(crate) fn next(&self, bits: &mut Bits<'_>) -> Result<Ac, Fault> {
        let entry = self.whole[bits.peek(SHORT) as usize];
        if entry != 0 {
            bits.skip(entry as u32 & 255)?;
            return Ok(Ac::Value {
                zeros: (entry >> 8 & 15) as usize,
                value: (entry >> 16) as i16,
            });
        }
        let symbol = self.table.symbol(bits)?;
        match (symbol >> 4, symbol & 15) {
            (15, 0) => Ok(Ac::Zeros),
            (run, 0) => Ok(Ac::End(run.into())),
            (zeros, size) => Ok(Ac::Value {
                zeros: usize::from(zeros),
                value: bits.value(u32::from(size))?,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes of every length but 9, the last of each length not used: 0, 10, 110 and so on, and at 16 bits a few.
    fn ladder() -> Huffman {
        let mut counts = [1; 16];
        (counts[8], counts[15]) = (0, 3);
        Huffman {
            counts,
            symbols: (0..17).map(|index| index * 13 + 1).collect(),
        }
    }

    /// The codes of a table in order, each with its length, worked out one at a time.
    fn codes(huffman: &Huffman) -> Vec<(u32, u32)> {
        let mut codes = Vec::new();
        let mut code = 0;
        for (length, &count) in (1u32..).zip(&huffman.counts) {
            for _ in 0..count {
                codes.push((code, length));
                code += 1;
            }
            code <<= 1;
        }
        codes
    }

    /// These bits from the top of three bytes, and nothing that stops them early.
    fn data(value: u32, length: u32) -> [u8; 3] {
        let [_, bytes @ ..] = (value << (24 - length)).to_be_bytes();
        bytes
    }

    #[test]
    fn every_code_gives_its_symbol_and_takes_its_length() {
        let huffman = ladder();
        let table = Table::of(&huffman);
        let codes = codes(&huffman);
        assert_eq!(codes.len(), huffman.symbols.len());
        for (&(code, length), &symbol) in codes.iter().zip(&huffman.symbols) {
            // stuffed where a byte is 0xFF
            let file: Vec<u8> = data(code, length)
                .into_iter()
                .flat_map(|byte| [byte, 0].into_iter().take(1 + usize::from(byte == 0xFF)))
                .collect();
            let mut bits = Bits::new(&file, 0);
            bits.fill();
            assert_eq!(table.symbol(&mut bits), Ok(symbol), "{code:b} of {length}");
            // 24 bits in all, less the code's
            assert!(bits.skip(24 - length).is_ok() && bits.skip(1).is_err());
        }
    }

    #[test]
    fn bits_that_are_no_code_are_refused_and_so_is_a_code_cut_short() {
        let read = |table: &Table, file: &[u8]| {
            let mut bits = Bits::new(file, 0);
            bits.fill();
            table.symbol(&mut bits)
        };
        let table = Table::of(&ladder());
        assert_eq!(read(&table, &[0xFF, 0, 0xFF, 0]), Err(Fault::NoCode));
        // the first eight bits of a longer code, and nothing after
        assert_eq!(read(&table, &[0xFF, 0]), Err(Fault::Ended));
        assert_eq!(read(&table, &[]), Err(Fault::Ended));
        // a table with no codes has no code for anything
        let none = Table::of(&Huffman {
            counts: [0; 16],
            symbols: Vec::new(),
        });
        assert_eq!(read(&none, &[0, 0]), Err(Fault::NoCode));
    }

    #[test]
    fn an_ac_code_gives_its_run_and_value_by_either_lookup() {
        // seven codes of three bits: values of 1, 6 and 7 bits, a run of 16, the end of a block, the end of a run
        // of 4 to 7 blocks, and a value of 15 bits
        let mut counts = [0; 16];
        counts[2] = 7;
        let table = AcTable::of(&Huffman {
            counts,
            symbols: vec![0x01, 0x36, 0x27, 0xF0, 0x00, 0x20, 0xEF],
        });
        let read = |code: u32, size: u32, stored: u32| {
            let file = data(code << size | stored, 3 + size);
            let mut bits = Bits::new(&file, 0);
            bits.fill();
            let ac = table.next(&mut bits)?;
            // and nothing past the value is taken
            assert!(bits.skip(24 - 3 - size).is_ok() && bits.skip(1).is_err());
            Ok::<_, Fault>(ac)
        };
        let value = |zeros, value| Ok(Ac::Value { zeros, value });
        assert_eq!(read(0, 1, 0), value(0, -1));
        assert_eq!(read(0, 1, 1), value(0, 1));
        assert_eq!(read(1, 6, 0), value(3, -63));
        assert_eq!(read(1, 6, 32), value(3, 32));
        assert_eq!(read(2, 7, 0), value(2, -127));
        assert_eq!(read(2, 7, 127), value(2, 127));
        assert_eq!(read(3, 0, 0), Ok(Ac::Zeros));
        assert_eq!(read(4, 0, 0), Ok(Ac::End(0)));
        assert_eq!(read(5, 0, 0), Ok(Ac::End(2)));
        assert_eq!(read(6, 15, 1), value(14, -32_766));
        // a value the data ends inside
        let mut bits = Bits::new(&[0b0100_0000], 0);
        bits.fill();
        assert_eq!(table.next(&mut bits), Err(Fault::Ended));
    }
}
