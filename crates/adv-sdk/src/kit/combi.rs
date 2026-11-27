//! Combinations and permutations in itertools order (lexicographic by position).

/// All `k`-element combinations of `items`, in itertools order. `k = 0` yields one empty list.
pub fn combinations<T: Clone>(items: &[T], k: usize) -> Combinations<T> {
    Combinations { items: items.to_vec(), idx: (0..k).collect(), first: true, done: k > items.len() }
}

/// Iterator returned by [`combinations`].
#[derive(Debug, Clone)]
pub struct Combinations<T> {
    items: Vec<T>,
    idx: Vec<usize>,
    first: bool,
    done: bool,
}

impl<T: Clone> Iterator for Combinations<T> {
    type Item = Vec<T>;
    fn next(&mut self) -> Option<Vec<T>> {
        if self.done {
            return None;
        }
        if self.first {
            self.first = false;
        } else {
            let (n, k) = (self.items.len(), self.idx.len());
            let Some(i) = (0..k).rev().find(|&i| self.idx[i] != i + n - k) else {
                self.done = true;
                return None;
            };
            self.idx[i] += 1;
            for j in i + 1..k {
                self.idx[j] = self.idx[j - 1] + 1;
            }
        }
        Some(self.idx.iter().map(|&i| self.items[i].clone()).collect())
    }
}

/// All orderings of `items`, in itertools order (lexicographic by position).
pub fn permutations<T: Clone>(items: &[T]) -> Permutations<T> {
    Permutations { items: items.to_vec(), idx: (0..items.len()).collect(), first: true, done: false }
}

/// Iterator returned by [`permutations`].
#[derive(Debug, Clone)]
pub struct Permutations<T> {
    items: Vec<T>,
    idx: Vec<usize>,
    first: bool,
    done: bool,
}

impl<T: Clone> Iterator for Permutations<T> {
    type Item = Vec<T>;
    fn next(&mut self) -> Option<Vec<T>> {
        if self.done {
            return None;
        }
        if self.first {
            self.first = false;
        } else if !next_permutation(&mut self.idx) {
            self.done = true;
            return None;
        }
        Some(self.idx.iter().map(|&i| self.items[i].clone()).collect())
    }
}

/// Rearrange into the next lexicographic permutation; false (and sorted) after the last one.
pub fn next_permutation<T: Ord>(v: &mut [T]) -> bool {
    if v.len() < 2 {
        return false;
    }
    let mut i = v.len() - 1;
    while i > 0 && v[i - 1] >= v[i] {
        i -= 1;
    }
    if i == 0 {
        v.reverse();
        return false;
    }
    let mut j = v.len() - 1;
    while v[j] <= v[i - 1] {
        j -= 1;
    }
    v.swap(i - 1, j);
    v[i..].reverse();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        assert_eq!(combinations(&[1, 2, 3, 4, 5], 3).count(), 10);
        assert_eq!(combinations(&[1, 2], 0).collect::<Vec<_>>(), vec![Vec::<i32>::new()]);
        assert_eq!(combinations(&[1, 2], 3).count(), 0);
        assert_eq!(permutations(&[1, 1, 2]).count(), 6);
        assert_eq!(permutations::<u8>(&[]).count(), 1);
    }
}
