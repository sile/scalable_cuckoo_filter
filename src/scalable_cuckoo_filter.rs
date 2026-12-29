use rand::{Rng, rngs::ThreadRng};
use siphasher::sip::SipHasher13;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use crate::cuckoo_filter::CuckooFilter;

/// Default Hasher.
pub type DefaultHasher = SipHasher13;

/// Default random number generator.
pub type DefaultRng = ThreadRng;

/// Builder for `ScalableCuckooFilter`.
#[derive(Debug)]
pub struct ScalableCuckooFilterBuilder<H = DefaultHasher, R = DefaultRng> {
    initial_capacity: usize,
    false_positive_probability: f64,
    entries_per_bucket: usize,
    max_kicks: usize,
    hasher: H,
    rng: R,
}
impl ScalableCuckooFilterBuilder<DefaultHasher, DefaultRng> {
    /// Makes a new `ScalableCuckooFilterBuilder` instance.
    pub fn new() -> Self {
        ScalableCuckooFilterBuilder {
            initial_capacity: 100_000,
            false_positive_probability: 0.001,
            entries_per_bucket: 4,
            max_kicks: 512,
            hasher: SipHasher13::new(),
            rng: rand::rng(),
        }
    }
}
impl<H: Hasher + Clone, R: Rng> ScalableCuckooFilterBuilder<H, R> {
    /// Sets the initial capacity (i.e., the number of estimated maximum items) of this filter.
    ///
    /// The default value is `100_000`.
    ///
    /// A value of `0` is allowed: the filter then starts at its minimum size (one bucket)
    /// and grows as items are inserted. Specifying `0` is not an error, but the filter
    /// will be slow to find items for a while because many small filters are created.
    #[must_use]
    pub fn initial_capacity(mut self, capacity_hint: usize) -> Self {
        self.initial_capacity = capacity_hint;
        self
    }

    /// Sets the expected upper bound of the false positive probability of this filter.
    ///
    /// The default value is `0.001`.
    ///
    /// # Note
    ///
    /// Fingerprints are derived from a 64-bit hash, so the fingerprint width is capped at
    /// 64 bits. This makes the lowest achievable false positive probability about `2^-64`:
    /// a smaller `probability` is accepted but cannot be honoured, as the width is clamped
    /// to 64 bits.
    ///
    /// # Panics
    ///
    /// This method panics if `probability` is not a non-negative number smaller than or equal to `1.0`.
    #[must_use]
    pub fn false_positive_probability(mut self, probability: f64) -> Self {
        assert!(0.0 < probability && probability <= 1.0);
        self.false_positive_probability = probability;
        self
    }

    /// Sets the number of entries per bucket of this filter.
    ///
    /// The default value is `4`.
    #[must_use]
    pub fn entries_per_bucket(mut self, n: usize) -> Self {
        self.entries_per_bucket = n;
        self
    }

    /// Sets the maximum number of relocations in an insertion.
    ///
    /// If this limit exceeded, the filter will be expanded.
    ///
    /// The default value is `512`.
    #[must_use]
    pub fn max_kicks(mut self, kicks: usize) -> Self {
        self.max_kicks = kicks;
        self
    }

    /// Sets the hasher of this filter.
    ///
    /// The default value if `DefaultHasher::new()`.
    pub fn hasher<T: Hasher>(self, hasher: T) -> ScalableCuckooFilterBuilder<T, R> {
        ScalableCuckooFilterBuilder {
            initial_capacity: self.initial_capacity,
            false_positive_probability: self.false_positive_probability,
            entries_per_bucket: self.entries_per_bucket,
            max_kicks: self.max_kicks,
            hasher,
            rng: self.rng,
        }
    }

    /// Sets the random number generator of this filter.
    ///
    /// The default value is `rand::thread_rng()`.
    pub fn rng<T: Rng>(self, rng: T) -> ScalableCuckooFilterBuilder<H, T> {
        ScalableCuckooFilterBuilder {
            initial_capacity: self.initial_capacity,
            false_positive_probability: self.false_positive_probability,
            entries_per_bucket: self.entries_per_bucket,
            max_kicks: self.max_kicks,
            hasher: self.hasher,
            rng,
        }
    }

    /// Builds a `ScalableCuckooFilter` instance.
    pub fn finish<T: Hash + ?Sized>(self) -> ScalableCuckooFilter<T, H, R> {
        let mut filter = ScalableCuckooFilter {
            hasher: self.hasher,
            rng: self.rng,
            initial_capacity: self.initial_capacity,
            false_positive_probability: self.false_positive_probability,
            entries_per_bucket: self.entries_per_bucket,
            max_kicks: self.max_kicks,
            filters: Vec::new(),
            _item: PhantomData,
        };
        filter.grow();
        filter
    }
}
impl Default for ScalableCuckooFilterBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "serde_support")]
use serde::{Deserialize, Serialize};

/// Scalable Cuckoo Filter.
///
/// T can be any type that implements the `Hash` trait.
/// If it contains inner references, you will need to introduce
/// two wrapper types like in this example.:
///
///
/// ```rust
/// #[derive(Hash)]
/// struct InnerTuple<'a>(&'a str, Option<&'a str>);
///
/// #[derive(Hash)]
/// struct MyTuple(InnerTuple<'static>);
///
/// impl<'a> std::borrow::Borrow<InnerTuple<'a>> for MyTuple {
///     fn borrow(&self) -> &InnerTuple<'a> {
///         &self.0
///     }
/// }
///
/// let mut filter = scalable_cuckoo_filter::ScalableCuckooFilter::<MyTuple>::new(1000, 0.05);
/// let a = "hello".to_string();
/// let q = InnerTuple(&a[..], None);
/// filter.insert(&q);
/// ```
#[derive(Debug)]
#[cfg_attr(feature = "serde_support", derive(Serialize, Deserialize))]
pub struct ScalableCuckooFilter<T: ?Sized, H = DefaultHasher, R = DefaultRng> {
    #[cfg_attr(feature = "serde_support", serde(skip))]
    hasher: H,
    filters: Vec<CuckooFilter>,
    initial_capacity: usize,
    false_positive_probability: f64,
    entries_per_bucket: usize,
    max_kicks: usize,
    #[cfg_attr(feature = "serde_support", serde(skip))]
    rng: R,
    _item: PhantomData<T>,
}
impl<T: Hash + ?Sized> ScalableCuckooFilter<T> {
    /// Makes a new `ScalableCuckooFilter` instance.
    ///
    /// `initial_capacity_hint` may be `0`, in which case the filter starts at its
    /// minimum size (one bucket) and grows as items are inserted.
    ///
    /// This is equivalent to the following expression:
    ///
    /// ```
    /// # use scalable_cuckoo_filter::{ScalableCuckooFilter, ScalableCuckooFilterBuilder};
    /// # let initial_capacity = 10;
    /// # let false_positive_probability = 0.1;
    /// # let _: ScalableCuckooFilter<()> =
    /// ScalableCuckooFilterBuilder::new()
    ///     .initial_capacity(initial_capacity)
    ///     .false_positive_probability(false_positive_probability)
    ///     .finish()
    /// # ;
    /// ```
    pub fn new(initial_capacity_hint: usize, false_positive_probability: f64) -> Self {
        ScalableCuckooFilterBuilder::new()
            .initial_capacity(initial_capacity_hint)
            .false_positive_probability(false_positive_probability)
            .finish()
    }
}
impl<T: Hash + ?Sized, H: Hasher + Clone, R: Rng> ScalableCuckooFilter<T, H, R> {
    /// Returns the approximate number of items inserted in this filter.
    pub fn len(&self) -> usize {
        self.filters.iter().map(|f| f.len()).sum()
    }

    /// Returns `true` if this filter contains no items, otherwise `false`.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the capacity (i.e., the upper bound of acceptable items count) of this filter.
    ///
    /// "capacity" is upper bound of the number of items can be inserted into the filter without resizing.
    pub fn capacity(&self) -> usize {
        self.filters.iter().map(|f| f.capacity()).sum()
    }

    /// Returns the number of bits being used for representing this filter.
    pub fn bits(&self) -> u64 {
        self.filters.iter().map(|f| f.bits()).sum()
    }

    /// Returns the false positive probability.
    pub fn false_positive_probability(&self) -> f64 {
        self.false_positive_probability
    }

    /// Returns the number of elements in each buckets.
    pub fn entries_per_bucket(&self) -> usize {
        self.entries_per_bucket
    }

    /// Returns the number of kicks before the filter grows.
    pub fn max_kicks(&self) -> usize {
        self.max_kicks
    }

    /// Returns `true` if this filter may contain `item`, otherwise `false`.
    //pub fn contains(&self, item: &T) -> bool {
    pub fn contains<U>(&self, item: &U) -> bool
    where
        T: std::borrow::Borrow<U>,
        U: Hash + ?Sized,
    {
        let item_hash = crate::hash(&self.hasher, item);
        self.contains_hash(item_hash)
    }

    fn contains_hash(&self, item_hash: u64) -> bool {
        self.filters
            .iter()
            .any(|f| f.contains(&self.hasher, item_hash))
    }

    /// Inserts `item` into this filter.
    ///
    /// If the current filter becomes full, it will be expanded automatically.
    ///
    /// # Note
    ///
    /// Cuckoo Filter algorithm is unable to differentiate between two items with
    /// the same fingerprint, so every [`insert`](Self::insert) method call will add a new entry
    /// even if the same item is inserted multiple times.
    ///
    /// This behavior is necessary to avoid false negatives when using the [`remove`](Self::remove) method.
    /// However, if you do not plan to use the [`remove`](Self::remove) method, you can prevent potential
    /// duplicate insertions by checking for the existence of the item before insertion,
    /// as shown below:
    ///
    /// ```
    /// use scalable_cuckoo_filter::ScalableCuckooFilter;
    ///
    /// let mut filter = ScalableCuckooFilter::<str>::new(1000, 0.001);
    /// let items = ["foo", "bar", "foo", "baz"];
    ///
    /// for item in &items {
    ///     if !filter.contains(item) {
    ///         filter.insert(item);
    ///     }
    /// }
    /// ```
    pub fn insert<U>(&mut self, item: &U)
    where
        T: std::borrow::Borrow<U>,
        U: Hash + ?Sized,
    {
        let item_hash = crate::hash(&self.hasher, item);
        self.insert_hash(item_hash);
    }
    fn insert_hash(&mut self, item_hash: u64) {
        let last = self.filters.len() - 1;
        self.filters[last].insert(&self.hasher, &mut self.rng, item_hash);
        if self.filters[last].is_nearly_full() {
            self.grow();
        }
    }

    /// Insert `item` into this filter - if not already inserted.
    ///
    /// This is equvialent to the following:
    /// ```
    /// use scalable_cuckoo_filter::ScalableCuckooFilter;
    ///
    /// let mut filter = ScalableCuckooFilter::<str>::new(1000, 0.001);
    /// let item = "foo";
    ///
    /// if !filter.contains(item) {
    ///     filter.insert(item)
    ///}
    ///```
    /// but `insert_if_not_contained` is more efficient since it only hashes the item once.
    ///
    /// See `insert` method for notes on duplicate insertions.
    ///
    /// Returns whether the `item` was already in the container.
    pub fn insert_if_not_contained<U>(&mut self, item: &U) -> bool
    where
        T: std::borrow::Borrow<U>,
        U: Hash + ?Sized,
    {
        let item_hash = crate::hash(&self.hasher, item);
        if !self.contains_hash(item_hash) {
            self.insert_hash(item_hash);
            false
        } else {
            true
        }
    }

    /// Shrinks the capacity of this filter as much as possible.
    pub fn shrink_to_fit(&mut self) {
        for f in &mut self.filters {
            f.shrink_to_fit(&self.hasher, &mut self.rng);
        }
    }

    /// Removes `item` from this filter.
    ///
    /// This method returns `true` if an entry with the same fingerprint as `item` has been removed, otherwise it returns `false`.
    pub fn remove<U>(&mut self, item: &U) -> bool
    where
        T: std::borrow::Borrow<U>,
        U: Hash + ?Sized,
    {
        let item_hash = crate::hash(&self.hasher, item);
        for filter in &mut self.filters {
            let removed = filter.remove(&self.hasher, item_hash);
            if removed {
                return true;
            }
        }
        false
    }

    fn grow(&mut self) {
        // Double the current capacity. This does not use the number of filters,
        // because `shrink_to_fit` can make the filters smaller.
        let capacity = self.initial_capacity.max(self.capacity());
        let probability =
            self.false_positive_probability / 2f64.powi(self.filters.len() as i32 + 1);
        let fingerprint_bitwidth = ((1.0 / probability).log2()
            + ((2 * self.entries_per_bucket) as f64).log2())
        .ceil() as usize;
        // A fingerprint is a part of a 64-bit hash, so it cannot be wider than that.
        let fingerprint_bitwidth = fingerprint_bitwidth.min(64);
        let filter = CuckooFilter::new(
            fingerprint_bitwidth,
            self.entries_per_bucket,
            capacity,
            self.max_kicks,
        );
        self.filters.push(filter);
    }
}
impl<T: Hash + ?Sized, H: Hasher + Clone, R: Rng + Clone> Clone for ScalableCuckooFilter<T, H, R> {
    fn clone(&self) -> Self {
        Self {
            hasher: self.hasher.clone(),
            filters: self.filters.clone(),
            initial_capacity: self.initial_capacity,
            false_positive_probability: self.false_positive_probability,
            entries_per_bucket: self.entries_per_bucket,
            max_kicks: self.max_kicks,
            rng: self.rng.clone(),
            _item: self._item,
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn it_works() {
        let mut filter = ScalableCuckooFilter::<str>::new(1000, 0.001);
        assert!(filter.is_empty());
        assert_eq!(filter.bits(), 14_336);

        assert!(!filter.contains("foo"));
        filter.insert("foo");
        assert!(filter.contains("foo"));
    }

    #[test]
    fn clone_string_and_str() {
        let mut filter: ScalableCuckooFilter<String> = ScalableCuckooFilter::new(1000, 0.001);
        let x = "foo".to_owned();
        filter.insert(&x);
        let cloned = filter.clone();
        assert!(filter.contains(&"foo".to_string()));
        assert!(cloned.contains(&"foo".to_string()));

        let mut filter: ScalableCuckooFilter<str> = ScalableCuckooFilter::new(1000, 0.001);
        let x = "foo";
        filter.insert(x);
        let cloned = filter.clone();
        assert!(filter.contains("foo"));
        assert!(cloned.contains("foo"));
    }

    #[test]
    fn insert_works() {
        use rand::{SeedableRng, rngs::StdRng};

        let mut seed = [0; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = i as u8;
        }

        let rng: StdRng = SeedableRng::from_seed(seed);
        let mut filter: ScalableCuckooFilter<u64, _, _> = ScalableCuckooFilterBuilder::new()
            .initial_capacity(100)
            .false_positive_probability(0.00001)
            .rng(rng)
            .finish();
        for i in 0..10_000 {
            assert!(!filter.contains(&i));
            filter.insert(&i);
            assert!(filter.contains(&i));
        }
        assert_eq!(filter.len(), 10_000);
    }

    #[test]
    fn remove_works() {
        use rand::{SeedableRng, rngs::StdRng};

        let mut seed = [0; 32];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = i as u8;
        }

        let rng: StdRng = SeedableRng::from_seed(seed);
        let mut filter = ScalableCuckooFilterBuilder::new()
            .initial_capacity(100)
            .false_positive_probability(0.00001)
            .rng(rng)
            .finish::<usize>();

        for i in 0..10_000 {
            filter.insert(&i);
        }
        for i in 0..10_000 {
            assert!(filter.remove(&i));
            assert!(!filter.contains(&i));
        }
        for i in 0..10_000 {
            assert!(!filter.remove(&i));
        }
    }

    #[test]
    fn fingerprint_collision_remove_works() {
        let mut filter = ScalableCuckooFilter::<str>::new(1000, 0.001);
        filter.insert("foo");
        filter.insert("foo");
        assert!(filter.contains("foo"));

        filter.remove("foo");
        assert!(filter.contains("foo"));

        filter.remove("foo");
        assert!(!filter.contains("foo"));
    }

    #[test]
    fn shrink_to_fit_works() {
        let mut filter = ScalableCuckooFilter::<i32>::new(1000, 0.001);
        for i in 0..100 {
            filter.insert(&i);
        }
        assert_eq!(filter.capacity(), 1024);
        assert_eq!(filter.bits(), 14336);

        filter.shrink_to_fit();
        for i in 0..100 {
            assert!(filter.contains(&i));
        }
        assert_eq!(filter.capacity(), 128);
        assert_eq!(filter.bits(), 1792);
    }

    #[test]
    fn shrink_to_fit_keeps_zero_fingerprint_items() {
        // With this probability, item 216 has a zero fingerprint in the first filter,
        // so it is kept outside the buckets.
        let mut filter = ScalableCuckooFilter::<u64>::new(1000, 0.1);
        for i in 0..300 {
            filter.insert(&i);
        }

        filter.shrink_to_fit();
        for i in 0..300 {
            assert!(filter.contains(&i));
        }
        assert_eq!(filter.len(), 300);
    }

    #[test]
    fn insert_after_shrink_to_fit_keeps_capacity_small() {
        let mut filter = ScalableCuckooFilter::<u64>::new(1000, 0.001);
        for i in 0..100 {
            if i % 10 == 0 {
                filter.shrink_to_fit();
            }
            filter.insert(&i);
        }
        for i in 0..100 {
            assert!(filter.contains(&i));
        }
        // Without shrinking, the capacity would be 1024.
        assert!(filter.capacity() < 2048);
    }

    #[test]
    fn zero_initial_capacity_works() {
        let mut filter = ScalableCuckooFilter::<u64>::new(0, 0.001);
        for i in 0..1000 {
            filter.insert(&i);
        }
        for i in 0..1000 {
            assert!(filter.contains(&i));
        }
    }

    #[test]
    fn small_false_positive_probability_works() {
        // The first filter asks for fingerprints of 57 to 70 bits (the limit is 64).
        for i in 53..=66 {
            let mut filter = ScalableCuckooFilter::<u64>::new(100, 2f64.powi(-i));
            for item in 0..1000 {
                filter.insert(&item);
            }
            for item in 0..1000 {
                assert!(filter.contains(&item));
            }
            for item in 1000..2000 {
                assert!(!filter.contains(&item));
            }
            for item in 0..1000 {
                assert!(filter.remove(&item));
                assert!(!filter.contains(&item));
            }
        }
    }

    #[test]
    fn remove_absent_zero_fingerprint_item() {
        // With this probability, item 216 has a zero fingerprint in the first filter.
        let mut filter = ScalableCuckooFilter::<u64>::new(1000, 0.1);
        filter.insert(&1);

        assert!(!filter.remove(&216));
        assert_eq!(filter.len(), 1);
        assert!(filter.contains(&1));
    }

    #[test]
    fn info_params() {
        let mut filter = ScalableCuckooFilter::<u64>::new(10, 0.001);

        // constant values
        assert_eq!(filter.max_kicks(), 512);
        assert_eq!(filter.entries_per_bucket(), 4);
        assert_eq!(filter.false_positive_probability(), 0.001);
        // dynamic values
        assert_eq!(filter.bits(), 224);
        assert_eq!(filter.capacity(), 16);

        for i in 0..100 {
            filter.insert(&i);
        }

        assert_eq!(filter.bits(), 2752);
        assert_eq!(filter.capacity(), 114);
    }

    #[test]
    #[cfg(feature = "serde_support")]
    fn serialize_dezerialize_works() {
        let mut filter = ScalableCuckooFilter::<usize>::new(1000, 0.001);
        for i in 0..100 {
            filter.insert(&i);
        }
        filter.shrink_to_fit();
        let serialized = serde_json::to_string(&filter).unwrap();
        let deserialized: ScalableCuckooFilter<usize> = serde_json::from_str(&serialized).unwrap();
        for i in 0..100 {
            assert!(filter.contains(&i));
            assert!(deserialized.contains(&i));
        }
    }
}
