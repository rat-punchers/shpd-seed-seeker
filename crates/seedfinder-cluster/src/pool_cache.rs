//! Wire types and bounded LRU query cache for the Seed Guild pool volunteer.

use serde::Deserialize;
use std::collections::{HashMap, VecDeque};

pub(crate) const MAX_CACHED_QUERIES: usize = 256;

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
    #[serde(rename_all = "camelCase")]
    Work {
        job_id: String,
        lease_id: u64,
        start_seed: u64,
        end_seed_exclusive: u64,
        query_json: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Cancel {
        job_id: String,
    },
    Error {
        message: String,
    },
}

/// Bounded LRU cache for job queries that never evicts the currently active job.
pub(crate) struct QueryCache {
    cap: usize,
    map: HashMap<String, String>,
    order: VecDeque<String>,
}

impl QueryCache {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub(crate) fn insert(&mut self, job_id: String, query: String, protected: Option<&str>) {
        if self.map.contains_key(&job_id) {
            self.map.insert(job_id.clone(), query);
            self.touch(&job_id);
            return;
        }
        let mut rotated = 0;
        while self.map.len() >= self.cap && rotated < self.order.len() {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if protected == Some(oldest.as_str()) {
                self.order.push_back(oldest);
                rotated += 1;
            } else {
                self.map.remove(&oldest);
            }
        }
        self.order.push_back(job_id.clone());
        self.map.insert(job_id, query);
    }

    pub(crate) fn get(&mut self, job_id: &str) -> Option<String> {
        let query = self.map.get(job_id)?.clone();
        self.touch(job_id);
        Some(query)
    }

    pub(crate) fn remove(&mut self, job_id: &str) {
        if self.map.remove(job_id).is_some() {
            self.order.retain(|id| id != job_id);
        }
    }

    fn touch(&mut self, job_id: &str) {
        self.order.retain(|id| id != job_id);
        self.order.push_back(job_id.to_owned());
    }
}
