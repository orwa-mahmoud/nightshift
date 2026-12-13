//! Spans of time on one line: how long a set of them covers together.

use std::ops::{Add, Sub};

/// The length `spans` cover together, overlaps counted once; zero for no spans.
#[must_use]
pub fn covered<T>(spans: &[(T, T)]) -> T
where
    T: Copy + Ord + Default + Add<Output = T> + Sub<Output = T>,
{
    let mut sorted = spans.to_vec();
    sorted.sort_by_key(|(start, _)| *start);
    let Some((&(first_start, first_end), rest)) = sorted.split_first() else {
        return T::default();
    };
    let (mut cs, mut ce, mut got) = (first_start, first_end, T::default());
    for &(start, end) in rest {
        if start <= ce {
            ce = ce.max(end);
        } else {
            got = got + (ce - cs);
            cs = start;
            ce = end;
        }
    }
    got + (ce - cs)
}

#[cfg(test)]
mod tests {
    use super::covered;

    #[test]
    fn overlapping_spans_count_once() {
        assert_eq!(covered(&[(5_i64, 9), (0, 3), (2, 4)]), 8);
        assert_eq!(covered::<i128>(&[]), 0);
    }
}
