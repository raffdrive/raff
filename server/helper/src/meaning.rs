//! What a text is about, in little room: 384 numbers with 4 bits each.

use std::array;

use crate::model::NUMBERS;

/// So many words of 64 bits: 4 bits for each number. In our test, that found as much as all 32.
pub const WORDS: usize = NUMBERS / 16;
pub const BYTES: usize = WORDS * 8;

/// What a text is about. Only the direction counts, not how long it is.
#[derive(Clone, Copy)]
pub struct Meaning(pub [u64; WORDS]);

impl Meaning {
    pub fn of(numbers: &[f32; NUMBERS]) -> Self {
        // Nearly all numbers are within three times the usual one, and those become -7 to 7.
        let usual = (numbers.iter().map(|it| it * it).sum::<f32>() / NUMBERS as f32).sqrt();
        let small = numbers.map(|it| (it / usual * 7.0 / 3.0).round().clamp(-7.0, 7.0) as i8 + 8);
        let (low, high) = small.split_at(NUMBERS / 2);
        let mut both = low.iter().zip(high).map(|(low, high)| (low | high << 4).cast_unsigned());
        Self(array::from_fn(|_| {
            u64::from_le_bytes(array::from_fn(|_| both.next().unwrap_or_default()))
        }))
    }

    pub fn bytes(&self) -> [u8; BYTES] {
        let mut bytes = [0; BYTES];
        for (bytes, word) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(self.0) {
            *bytes = word.to_le_bytes();
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8; BYTES]) -> Self {
        let mut words = bytes.as_chunks::<8>().0.iter();
        Self(array::from_fn(|_| words.next().map_or(0, |word| u64::from_le_bytes(*word))))
    }

    /// From -7 to 7.
    pub fn numbers(&self) -> [i8; NUMBERS] {
        let mut numbers = [0; NUMBERS];
        let (low, high) = numbers.split_at_mut(NUMBERS / 2);
        let bytes = self.0.iter().flat_map(|word| word.to_le_bytes());
        for ((low, high), both) in low.iter_mut().zip(high).zip(bytes) {
            (*low, *high) = ((both & 15).cast_signed() - 8, (both >> 4).cast_signed() - 8);
        }
        numbers
    }
}

/// Made for comparing it with millions: the numbers in the same order as the halves of the bytes.
#[derive(Clone, Copy)]
pub struct Question {
    low: [i16; NUMBERS / 2],
    high: [i16; NUMBERS / 2],
    long: f32,
}

impl Question {
    pub fn new(meaning: &Meaning) -> Self {
        let mut numbers = meaning.numbers().into_iter().map(i16::from);
        let long = numbers.clone().map(|it| i32::from(it * it)).sum::<i32>() as f32;
        let mut half = || array::from_fn(|_| numbers.next().unwrap_or_default());
        Self { low: half(), high: half(), long: long.sqrt() }
    }

    /// From 0, nothing in common, to 1, the same. Below 0 they are about other things.
    pub fn near(&self, other: &Meaning) -> f32 {
        let (mut both, mut long) = (0, 0);
        for ((byte, a), b) in other.bytes().iter().zip(&self.low).zip(&self.high) {
            let (low, high) = (i16::from(byte & 15) - 8, i16::from(byte >> 4) - 8);
            both += i32::from(low * a + high * b);
            long += i32::from(low * low + high * high);
        }
        both as f32 / (self.long * (long as f32).sqrt()).max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(step: f32) -> [f32; NUMBERS] {
        array::from_fn(|at| (at as f32 * step).sin())
    }

    #[test]
    fn little_room_is_enough() {
        let one = Meaning::of(&wave(0.7));
        let near = |other: [f32; NUMBERS]| Question::new(&one).near(&Meaning::of(&other));
        assert!(near(wave(0.7)) > 0.999, "{}", near(wave(0.7)));
        assert!(near(wave(0.7).map(|it| it * 40.0)) > 0.999, "how long it is does not count");
        assert!(near(wave(0.7).map(|it| -it)) < -0.99);
        assert!(near(wave(1.9)).abs() < 0.05, "{}", near(wave(1.9)));
        assert!(near([0.0; NUMBERS]).abs() < 0.05);
        assert_eq!(Meaning::from_bytes(&one.bytes()).0, one.0);
    }
}
