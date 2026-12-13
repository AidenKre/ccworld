//! Tests of [`SmallMap`]: it must answer as a `BTreeMap` does, and hold no spare to speak of.

use super::SmallMap;
use std::collections::BTreeMap;
use std::ops::Bound;

/// A seeded xorshift: the same operations on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn same(small: &SmallMap<u64, u64>, tree: &BTreeMap<u64, u64>) {
    assert_eq!(small.len(), tree.len());
    assert_eq!(small.is_empty(), tree.is_empty());
    assert!(small.iter().eq(tree.iter()));
    assert!(small.keys().eq(tree.keys()));
    assert!(small.values().eq(tree.values()));
    assert!(small.keys().rev().eq(tree.keys().rev()));
    assert_eq!(format!("{small:?}"), format!("{tree:?}"));
}

#[test]
fn matches_a_btree_map_over_random_operations() {
    for seed in 1..=20_u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (mut small, mut tree) = (SmallMap::new(), BTreeMap::new());
        let span = [4, 20, 300][usize::try_from(seed % 3).unwrap()];
        for step in 0..600 {
            let key = rng.below(span);
            let value = rng.below(1000);
            match rng.below(9) {
                0 | 1 => assert_eq!(small.insert(key, value), tree.insert(key, value)),
                2 => assert_eq!(small.remove(&key), tree.remove(&key)),
                3 => assert_eq!(small.get(&key), tree.get(&key)),
                4 => assert_eq!(small.contains_key(&key), tree.contains_key(&key)),
                5 => {
                    *small.entry(key).or_default() += value;
                    *tree.entry(key).or_default() += value;
                }
                6 => {
                    let (a, b) = (small.get_mut(&key), tree.get_mut(&key));
                    assert_eq!(a, b);
                    if let (Some(a), Some(b)) = (a, b) {
                        *a += 1;
                        *b += 1;
                    }
                }
                7 => {
                    let (lo, hi) = (rng.below(span), rng.below(span));
                    let (lo, hi) = (lo.min(hi), lo.max(hi));
                    assert!(small.range(lo..hi).eq(tree.range(lo..hi)));
                    assert!(small.range(lo..=hi).eq(tree.range(lo..=hi)));
                    assert!(small.range(lo..).eq(tree.range(lo..)));
                    assert!(small.range(..hi).eq(tree.range(..hi)));
                    assert!(small.range(..=hi).eq(tree.range(..=hi)));
                    let excl = (Bound::Excluded(lo), Bound::Included(hi));
                    assert!(small.range(excl).eq(tree.range(excl)));
                }
                _ => {
                    let modulus = 2 + rng.below(4);
                    small.retain(|k, v| (*k + *v) % modulus != 0);
                    tree.retain(|k, v| (*k + *v) % modulus != 0);
                }
            }
            if step % 25 == 0 {
                same(&small, &tree);
            }
        }
        same(&small, &tree);
        let mut cloned = small.clone();
        assert_eq!(cloned, small);
        cloned.insert(span + 1, 1);
        assert_ne!(cloned, small);
        assert!(small.into_iter().eq(tree));
    }
}

#[test]
fn collects_and_extends_as_a_btree_map_does() {
    let pairs = [(3, 'a'), (1, 'b'), (3, 'c'), (2, 'd'), (1, 'e')];
    let small: SmallMap<u8, char> = pairs.into_iter().collect();
    let tree: BTreeMap<u8, char> = pairs.into_iter().collect();
    assert!(small.iter().eq(tree.iter()));
    assert_eq!(small, SmallMap::from(pairs));
    let sorted: SmallMap<u8, char> = [(1, 'x'), (2, 'y')].into_iter().collect();
    assert_eq!(format!("{sorted:?}"), "{1: 'x', 2: 'y'}");

    let (mut small, mut tree) = (small, tree);
    small.extend([(2, 'z'), (9, 'q')]);
    tree.extend([(2, 'z'), (9, 'q')]);
    assert!(small.iter().eq(tree.iter()));
}

#[test]
fn looks_up_strings_by_str_and_changes_values_in_place() {
    let mut map: SmallMap<String, u32> = SmallMap::new();
    map.insert("b".to_owned(), 2);
    map.insert("a".to_owned(), 1);
    assert_eq!(map.get("a"), Some(&1));
    assert_eq!(map.get("c"), None);
    for (_, v) in &mut map {
        *v *= 10;
    }
    map.iter_mut().for_each(|(_, v)| *v += 1);
    for v in map.values_mut() {
        *v += 1;
    }
    assert_eq!(
        map.iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<Vec<_>>(),
        [("a", 12), ("b", 22)]
    );
    assert_eq!(map.remove("a"), Some(12));
    assert_eq!(map.entry("c".to_owned()).or_insert_with(|| 7), &7);
    assert_eq!(map.entry("c".to_owned()).or_insert_with(|| 8), &7);
    assert_eq!((&map).into_iter().count(), 2);
    map.clear();
    assert!(map.is_empty());
}

#[test]
fn an_end_before_the_start_gives_nothing() {
    let map = SmallMap::from([(1, ()), (2, ()), (3, ())]);
    assert_eq!(
        map.range((Bound::Included(3), Bound::Excluded(1))).count(),
        0
    );
    assert_eq!(map.range(2..2).count(), 0);
}

#[test]
fn holds_little_beyond_what_it_has() {
    let mut map = SmallMap::new();
    for key in 0..200_u64 {
        map.insert(key, [0_u64; 7]);
        assert!(map.items.capacity() <= map.len() + map.len() / 8 + 1);
    }
    let first: SmallMap<u64, u64> = SmallMap::from([(1, 1)]);
    assert_eq!(first.items.capacity(), 1);
    let collected: SmallMap<u64, u64> = (0..5).filter(|k| k % 2 == 0).map(|k| (k, k)).collect();
    assert_eq!(collected.items.capacity(), 3);
    let mut grown: SmallMap<u64, u64> = (0..10).map(|k| (k, k)).collect();
    grown.insert(100, 1);
    grown.shrink_to_fit();
    assert_eq!(grown.items.capacity(), 11);
    assert_eq!(map.clone().items.capacity(), 200);
}
