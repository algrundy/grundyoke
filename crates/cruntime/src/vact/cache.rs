//! Byte-bounded LRU of compiled components, ported from Valle's
//! `vworker/src/component_cache.rs`. The weight is the immutable component
//! artifact size: Wasmtime keeps additional executable memory, but this keeps
//! the configured limit enforceable instead of growing for the process
//! lifetime.

use std::collections::HashMap;
use std::sync::Arc;

pub(super) struct CompiledCache<T> {
    maximum_bytes: u64,
    bytes: u64,
    clock: u64,
    entries: HashMap<String, Entry<T>>,
}

struct Entry<T> {
    value: Arc<T>,
    weight_bytes: u64,
    last_used: u64,
}

impl<T> CompiledCache<T> {
    pub(super) fn new(maximum_bytes: u64) -> Self {
        Self {
            maximum_bytes,
            bytes: 0,
            clock: 0,
            entries: HashMap::new(),
        }
    }

    pub(super) fn get(&mut self, key: &str) -> Option<Arc<T>> {
        self.clock = self.clock.saturating_add(1);
        let entry = self.entries.get_mut(key)?;
        entry.last_used = self.clock;
        Some(Arc::clone(&entry.value))
    }

    /// Returns false when the entry cannot fit at all; the caller still uses
    /// the compiled value for its own invocation.
    pub(super) fn insert(&mut self, key: String, weight_bytes: u64, value: Arc<T>) -> bool {
        if weight_bytes == 0 || weight_bytes > self.maximum_bytes {
            return false;
        }
        self.clock = self.clock.saturating_add(1);
        if let Some(replaced) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(replaced.weight_bytes);
        }
        while self.bytes.saturating_add(weight_bytes) > self.maximum_bytes {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                return false;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.weight_bytes);
            }
        }
        self.entries.insert(
            key,
            Entry {
                value,
                weight_bytes,
                last_used: self.clock,
            },
        );
        self.bytes = self.bytes.saturating_add(weight_bytes);
        true
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn bytes(&self) -> u64 {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_the_least_recently_used_entry_to_hold_the_limit() {
        let mut cache = CompiledCache::new(10);
        assert!(cache.insert("a".into(), 6, Arc::new(1)));
        assert!(cache.insert("b".into(), 4, Arc::new(2)));
        assert!(cache.get("a").is_some());
        assert!(cache.insert("c".into(), 4, Arc::new(3)));
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_none());
        assert_eq!(*cache.get("c").unwrap(), 3);
        assert_eq!(cache.bytes(), 10);
        assert!(!cache.insert("huge".into(), 11, Arc::new(4)));
    }
}
