//! Wire types and bounded LRU query cache for the Seed Guild pool volunteer.

use crate::pool_scan::valid_packet_range;
use crate::wire::{valid_identifier, valid_query_size};
use serde::Deserialize;
use std::collections::VecDeque;

pub(crate) const MAX_CACHED_QUERIES: usize = 256;
const MAX_CACHE_BYTES: usize = 4 * 1024 * 1024;

#[must_use]
pub fn valid_job_id(id: &str) -> bool {
    valid_identifier(id)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum ServerEvent {
    Welcome {
        volunteers: usize,
        searches: usize,
    },
    Idle {
        volunteers: usize,
    },
    Work(Work),
    #[serde(rename_all = "camelCase")]
    Cancel {
        job_id: String,
    },
    Error {
        message: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Work {
    pub job_id: String,
    pub lease_id: u64,
    pub start_seed: u64,
    pub end_seed_exclusive: u64,
    // Only omission means "reuse the cached query". Explicit null is invalid.
    #[serde(default, deserialize_with = "present_query")]
    pub query_json: Option<String>,
}

fn present_query<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

/// Least recently used first. Boxed strings keep the byte accounting exact even
/// if a caller supplies strings with excess capacity.
pub(crate) struct QueryCache {
    cap: usize,
    bytes: usize,
    entries: VecDeque<(Box<str>, Box<str>)>,
}

impl QueryCache {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            cap: cap.clamp(1, MAX_CACHED_QUERIES),
            bytes: 0,
            entries: VecDeque::new(),
        }
    }

    pub(crate) fn resolve(&mut self, work: &mut Work, protected: Option<&str>) -> Option<String> {
        if !valid_job_id(&work.job_id)
            || work.lease_id == 0
            || !valid_packet_range(work.start_seed, work.end_seed_exclusive)
        {
            return None;
        }
        if let Some(query) = work.query_json.take() {
            if !self.insert(work.job_id.clone(), query, protected) {
                return None;
            }
        }
        self.get(&work.job_id)
    }

    pub(crate) fn insert(
        &mut self,
        job_id: String,
        query: String,
        protected: Option<&str>,
    ) -> bool {
        if !valid_job_id(&job_id) || !valid_query_size(&query) {
            return false;
        }
        self.remove(&job_id);
        let size = job_id.len() + query.len();
        while self.entries.len() >= self.cap || self.bytes + size > MAX_CACHE_BYTES {
            let Some(i) = self
                .entries
                .iter()
                .position(|(id, _)| Some(id.as_ref()) != protected)
            else {
                return false;
            };
            self.evict(i);
        }
        self.bytes += size;
        self.entries
            .push_back((job_id.into_boxed_str(), query.into_boxed_str()));
        true
    }

    fn index(&self, job_id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|(id, _)| id.as_ref() == job_id)
    }

    pub(crate) fn get(&mut self, job_id: &str) -> Option<String> {
        let entry = self.entries.remove(self.index(job_id)?)?;
        let query = entry.1.to_string();
        self.entries.push_back(entry);
        Some(query)
    }

    fn evict(&mut self, index: usize) {
        if let Some((id, query)) = self.entries.remove(index) {
            self.bytes -= id.len() + query.len();
        }
    }

    pub(crate) fn remove(&mut self, job_id: &str) {
        if let Some(i) = self.index(job_id) {
            self.evict(i);
        }
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests;
