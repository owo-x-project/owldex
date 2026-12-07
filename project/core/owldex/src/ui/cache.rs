//! UI 専用の有界メモリキャッシュ。正本やリポジトリには書き出さない。

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

const ENTRIES: usize = 64;
const MAX_ENTRY_BYTES: usize = 2 * 1024 * 1024;
type Value = Arc<OnceLock<Option<String>>>;

struct Entry {
    created: Instant,
    used: Instant,
    value: Value,
}

#[derive(Default)]
struct State {
    generation: u64,
    entries: HashMap<String, Entry>,
}

#[derive(Default)]
pub(crate) struct Cache(Mutex<State>);

impl Cache {
    pub fn generation(&self) -> u64 {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).generation
    }

    pub fn invalidate(&self) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.generation = state.generation.wrapping_add(1);
        state.entries.clear();
    }

    /// 同じ世代・キーの同時要求をまとめる。生成中は全体の錠を保持しない。
    pub fn get(
        &self,
        generation: u64,
        key: String,
        ttl: Duration,
        compute: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let now = Instant::now();
        let value = {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if state.generation != generation {
                drop(state);
                return compute();
            }
            if let Some(entry) = state.entries.get_mut(&key)
                && (entry.value.get().is_none() || now.duration_since(entry.created) < ttl)
            {
                entry.used = now;
                entry.value.clone()
            } else {
                state.entries.remove(&key);
                if state.entries.len() >= ENTRIES
                    && let Some(oldest) = state
                        .entries
                        .iter()
                        .min_by_key(|(_, e)| e.used)
                        .map(|(k, _)| k.clone())
                {
                    state.entries.remove(&oldest);
                }
                let value = Arc::new(OnceLock::new());
                state.entries.insert(
                    key.clone(),
                    Entry {
                        created: now,
                        used: now,
                        value: value.clone(),
                    },
                );
                value
            }
        };
        let result = value.get_or_init(compute);
        if result.as_ref().is_some_and(|s| s.len() > MAX_ENTRY_BYTES) {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if state
                .entries
                .get(&key)
                .is_some_and(|e| Arc::ptr_eq(&e.value, &value))
            {
                state.entries.remove(&key);
            }
        }
        result.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn 同時要求と世代の更新() {
        let cache = Cache::default();
        let calls = AtomicUsize::new(0);
        let generation = cache.generation();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    assert_eq!(
                        cache
                            .get(generation, "x".into(), Duration::from_secs(30), || {
                                calls.fetch_add(1, Ordering::Relaxed);
                                Some("a".into())
                            })
                            .as_deref(),
                        Some("a")
                    );
                });
            }
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        cache.invalidate();
        let next = cache.generation();
        assert_ne!(generation, next);
        assert_eq!(
            cache
                .get(generation, "x".into(), Duration::from_secs(30), || Some(
                    "old".into()
                ))
                .as_deref(),
            Some("old")
        );
        assert_eq!(
            cache
                .get(next, "x".into(), Duration::from_secs(30), || Some(
                    "new".into()
                ))
                .as_deref(),
            Some("new")
        );
    }

    #[test]
    fn 巨大な値と期限切れは保持しない() {
        let cache = Cache::default();
        let generation = cache.generation();
        let ttl = Duration::from_secs(30);
        let _ = cache.get(generation, "big".into(), ttl, || {
            Some("a".repeat(MAX_ENTRY_BYTES + 1))
        });
        assert!(cache.0.lock().unwrap().entries.is_empty());
        for i in 0..ENTRIES + 1 {
            let _ = cache.get(generation, i.to_string(), ttl, || Some("x".into()));
        }
        assert_eq!(cache.0.lock().unwrap().entries.len(), ENTRIES);
        assert_eq!(
            cache
                .get(generation, "1".into(), Duration::ZERO, || Some(
                    "fresh".into()
                ))
                .as_deref(),
            Some("fresh")
        );
    }
}
