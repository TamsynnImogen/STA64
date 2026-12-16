//! The order Roots' mission loader runs a condition monitor's hooks in.
//!
//! The loader keeps a monitor's hooks in a string-keyed hash map (MSVC's `unordered_map`), and a
//! poll or `stop()` walks a copy of it (`mmm_loader.dll`, read from the executable, static). Its
//! list keeps each bucket's ids together: a new id goes in front of the ids already in its bucket,
//! or at the end of the list when its bucket is empty; removing an id only unlinks it. The map
//! grows before an insert that would put more ids than buckets in it, and regroups the list in
//! order, each id in front of its new bucket's ids. The copy is built by inserting the ids in
//! list order into a map with the same bucket count, which reverses every bucket's ids, and the
//! copy is what runs.
//!
//! Without a regroup the reversals cancel: ids run in the order they were added, except that an
//! id whose bucket an earlier id holds runs right after that bucket's ids. After a regroup the
//! order follows the list, so [`HookMap`] keeps the list itself rather than a shorter rule.
//! Every step is integer arithmetic on the id's bytes: the same on every peer and in replays.

/// FNV-1a offset basis: the loader hashes an id with FNV-1a over its bytes, 32 bits (MSVC's
/// `std::hash<std::string>`; read from the executable, static).
const FNV_OFFSET: u32 = 0x811c_9dc5;
/// FNV-1a prime of the same hash (read from the executable, static).
const FNV_PRIME: u32 = 0x0100_0193;
/// Buckets of a new map; its maximum load factor is one id per bucket (read from the
/// executable, static).
const INITIAL_BUCKETS: usize = 8;
/// A map with fewer buckets than this grows by [`SMALL_GROWTH`], a larger one to the next power
/// of two above its size (read from the executable, static).
const SMALL_MAP_BUCKETS: usize = 512;
/// The growth factor of a map below [`SMALL_MAP_BUCKETS`] (read from the executable, static).
const SMALL_GROWTH: usize = 8;

/// The loader's hash of a hook id; callers keep it with the hook, so a walk only masks it.
pub(crate) fn hash(id: &str) -> u32 {
    id.bytes().fold(FNV_OFFSET, |h, b| (h ^ u32::from(b)).wrapping_mul(FNV_PRIME))
}

/// The bucket count of one monitor's hook map. The hooks themselves are kept by the caller in the
/// map's list order; every function here takes that list and a way to read an entry's [`hash`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HookMap {
    buckets: usize,
}

impl Default for HookMap {
    fn default() -> Self {
        HookMap { buckets: INITIAL_BUCKETS }
    }
}

impl HookMap {
    fn bucket(buckets: usize, hash: u32) -> usize {
        hash as usize & (buckets - 1)
    }

    /// Puts `item` in front of the entries of its bucket, or last when the bucket is empty.
    fn place<T>(list: &mut Vec<T>, item: T, bucket: &impl Fn(&T) -> usize) {
        let own = bucket(&item);
        match list.iter().position(|other| bucket(other) == own) {
            Some(front) => list.insert(front, item),
            None => list.push(item),
        }
    }

    /// Adds `item` (whose id the list does not hold yet) as the loader does, growing first when
    /// one more id would exceed one per bucket.
    pub(crate) fn insert<T>(&mut self, list: &mut Vec<T>, item: T, hash: impl Fn(&T) -> u32) {
        let size = list.len() + 1;
        let grow = size > self.buckets;
        if grow {
            let wanted = size.max(INITIAL_BUCKETS);
            let grown = if self.buckets < SMALL_MAP_BUCKETS && self.buckets * SMALL_GROWTH >= wanted {
                self.buckets * SMALL_GROWTH
            } else {
                wanted
            };
            self.buckets = grown.next_power_of_two();
        }
        let buckets = self.buckets;
        let bucket = |entry: &T| Self::bucket(buckets, hash(entry));
        if grow {
            for old in std::mem::take(list) {
                Self::place(list, old, &bucket);
            }
        }
        Self::place(list, item, &bucket);
    }

    /// The indices of `list` in the order a poll or `stop()` runs them: the order of the
    /// loader's copy of the map.
    pub(crate) fn walk<T>(&self, list: &[T], hash: impl Fn(&T) -> u32) -> Vec<usize> {
        let mut copy = Vec::with_capacity(list.len());
        for index in 0..list.len() {
            Self::place(&mut copy, index, &|i: &usize| Self::bucket(self.buckets, hash(&list[*i])));
        }
        copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(steps: &[(&'static str, bool)]) -> (HookMap, Vec<&'static str>) {
        let (mut map, mut list) = (HookMap::default(), Vec::new());
        for &(id, add) in steps {
            if add {
                map.insert(&mut list, id, |s| hash(s));
            } else {
                list.retain(|s| *s != id);
            }
        }
        let order = map.walk(&list, |s| hash(s)).into_iter().map(|i| list[i]).collect();
        (map, order)
    }

    fn adds(ids: &[&'static str]) -> Vec<(&'static str, bool)> {
        ids.iter().map(|&id| (id, true)).collect()
    }

    #[test]
    fn hash_is_fnv1a_32() {
        assert_eq!(hash(""), FNV_OFFSET);
        assert_eq!(hash("a"), 0xe40c_292c);
        assert_eq!(hash("foobar"), 0xbf9c_f968);
    }

    #[test]
    fn a_later_id_in_an_earlier_bucket_runs_after_that_bucket() {
        // alpha and bravo share a bucket of eight, charlie and delta another.
        let (_, order) = run(&adds(&["alpha", "charlie", "bravo", "delta", "echo"]));
        assert_eq!(order, ["alpha", "bravo", "charlie", "delta", "echo"]);
    }

    #[test]
    fn ids_in_separate_buckets_run_in_the_order_added() {
        let (_, order) = run(&adds(&["charlie", "alpha", "echo", "hotel"]));
        assert_eq!(order, ["charlie", "alpha", "echo", "hotel"]);
    }

    #[test]
    fn a_removed_and_added_id_runs_in_front_of_its_bucket() {
        let (_, order) = run(&[("alpha", true), ("charlie", true), ("bravo", true), ("alpha", false), ("alpha", true)]);
        assert_eq!(order, ["bravo", "alpha", "charlie"]);
    }

    #[test]
    fn growth_regroups_in_list_order() {
        let ids = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel"];
        let (map, before) = run(&adds(&ids));
        assert_eq!(map.buckets, INITIAL_BUCKETS);
        assert_eq!(before, ["alpha", "bravo", "charlie", "delta", "golf", "echo", "foxtrot", "hotel"]);
        let mut grown = adds(&ids);
        grown.push(("india", true));
        let (map, after) = run(&grown);
        assert_eq!(map.buckets, INITIAL_BUCKETS * SMALL_GROWTH);
        assert_eq!(after, ["bravo", "alpha", "golf", "delta", "charlie", "echo", "foxtrot", "hotel", "india"]);
    }

    #[test]
    fn large_maps_double() {
        let mut map = HookMap { buckets: SMALL_MAP_BUCKETS };
        let mut list: Vec<String> = (0..SMALL_MAP_BUCKETS).map(|n| format!("id{n}")).collect();
        map.insert(&mut list, "one more".to_owned(), |s| hash(s));
        assert_eq!(map.buckets, SMALL_MAP_BUCKETS * 2);
        assert_eq!(list.len(), SMALL_MAP_BUCKETS + 1);
        // Regrouped in the old list's order, each id in front of its new bucket's ids, then the
        // walk's copy reverses every bucket: buckets in order of first appearance, each in the
        // order the old list held its ids.
        let mut expected: Vec<Vec<String>> = Vec::new();
        let mut old: Vec<String> = (0..SMALL_MAP_BUCKETS).map(|n| format!("id{n}")).collect();
        old.push("one more".to_owned());
        for id in old {
            let bucket = HookMap::bucket(map.buckets, hash(&id));
            match expected.iter_mut().find(|group| HookMap::bucket(map.buckets, hash(&group[0])) == bucket) {
                Some(group) => group.push(id),
                None => expected.push(vec![id]),
            }
        }
        let walked: Vec<&String> = map.walk(&list, |s| hash(s)).into_iter().map(|i| &list[i]).collect();
        let expected: Vec<&String> = expected.iter().flatten().collect();
        assert_ne!(walked.iter().map(|s| s.as_str()).collect::<Vec<_>>(), (0..=SMALL_MAP_BUCKETS).map(|n| if n < SMALL_MAP_BUCKETS { format!("id{n}") } else { "one more".into() }).collect::<Vec<_>>(), "the ids collide, so the order differs from insertion");
        assert_eq!(walked, expected);
    }
}
