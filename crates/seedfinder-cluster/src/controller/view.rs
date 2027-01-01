//! User-facing controller snapshot. The controller credential never enters it.

use crate::ranges::{Lease, MAX_REMOTE_SLOTS};
use crate::wire::{MAX_WORKERS, valid_name};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Default, Serialize)]
pub(super) struct Stats {
    pub active: usize,
    pub tested: u64,
    pub matches: usize,
    pub rate: f64,
    pub error: Option<&'static str>,
    #[serde(skip)]
    sample: Option<(Instant, u64)>,
}

impl Stats {
    pub fn sample(&mut self, now: Instant) {
        if self.active == 0 {
            self.sample = None;
            self.rate = 0.0;
            return;
        }
        let (at, tested) = *self.sample.get_or_insert((now, self.tested));
        let elapsed = now.duration_since(at);
        if elapsed >= Duration::from_millis(500) {
            #[allow(clippy::cast_precision_loss)]
            let rate = (self.tested - tested) as f64 / elapsed.as_secs_f64();
            self.rate = rate;
            self.sample = Some((now, self.tested));
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Peer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub online: bool,
    pub capacity: usize,
    pub workers: usize,
    #[serde(flatten, skip_deserializing)]
    pub stats: Stats,
}

impl Peer {
    pub fn valid(&self) -> bool {
        !self.id.is_empty()
            && self.id.len() <= 128
            && self.id != super::LOCAL
            && valid_name(&self.name)
            && matches!(self.kind.as_str(), "native" | "browser" | "headless")
            && (1..=MAX_WORKERS).contains(&self.capacity)
            && (1..=self.capacity).contains(&self.workers)
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct View {
    pub state: &'static str,
    pub hosting: bool,
    #[serde(skip)]
    pub invite: Option<(String, bool)>,
    pub origin: Option<String>,
    pub error: Option<&'static str>,
    pub local: bool,
    pub searching: bool,
    pub waiting: bool,
    pub tested: u64,
    pub matches: usize,
    pub rate: f64,
    pub local_tested: u64,
    pub local_matches: usize,
    pub local_rate: f64,
    pub peers: Vec<Peer>,
}

impl View {
    pub fn idle() -> Self {
        Self {
            state: "idle",
            hosting: false,
            invite: None,
            origin: None,
            error: None,
            local: true,
            searching: false,
            waiting: false,
            tested: 0,
            matches: 0,
            rate: 0.0,
            local_tested: 0,
            local_matches: 0,
            local_rate: 0.0,
            peers: Vec::new(),
        }
    }

    pub fn begin(&mut self, searching: bool) {
        self.error = None;
        for peer in &mut self.peers {
            peer.stats = Stats::default();
        }
        self.searching = searching;
        self.waiting = false;
        self.tested = 0;
        self.matches = 0;
        self.rate = 0.0;
        self.local_tested = 0;
        self.local_matches = 0;
        self.local_rate = 0.0;
    }

    pub fn offline(&mut self) {
        self.state = "reconnecting";
        self.invite = None;
        for peer in &mut self.peers {
            peer.online = false;
            peer.stats.active = 0;
            peer.stats.sample(Instant::now());
        }
        self.rate = self.local_rate;
    }

    pub fn finish(&mut self) {
        self.searching = false;
        self.waiting = false;
        self.rate = 0.0;
        self.local_rate = 0.0;
        if self.state != "error" {
            self.error = None;
        }
        for peer in &mut self.peers {
            peer.stats.active = 0;
            peer.stats.error = None;
            peer.stats.sample(Instant::now());
        }
    }

    pub fn has_healthy_peer(&self) -> bool {
        self.peers
            .iter()
            .any(|p| p.online && p.enabled && p.stats.error.is_none())
    }

    pub fn peer_stats_mut(&mut self, id: &str) -> Option<&mut Stats> {
        self.peers
            .iter_mut()
            .find(|p| p.id == id)
            .map(|p| &mut p.stats)
    }

    pub fn record_progress(&mut self, id: &str, local: &mut Stats, tested: u64, matches: usize) {
        self.tested += tested;
        self.matches += matches;
        if id == super::LOCAL {
            local.tested += tested;
            local.matches += matches;
            self.local_tested = local.tested;
            self.local_matches = local.matches;
        } else if let Some(stats) = self.peer_stats_mut(id) {
            stats.tested += tested;
            stats.matches += matches;
        }
    }

    pub fn stop_peers(&self, out: &mut Vec<Value>) {
        for peer in self.peers.iter().filter(|p| p.online) {
            out.push(json!({"type":"send","id":peer.id,"command":{"type":"stop"}}));
        }
    }

    pub fn stop_slot(id: &str, slot: usize) -> Value {
        json!({"type":"send","id":id,"command":{"type":"stop","slot":slot}})
    }

    pub fn scan_command(lease: &Lease, query: &str) -> Value {
        json!({
            "type":"send","id":lease.id,
            "command":{"type":"scan","slot":lease.slot,"job":lease.job,"queryJson":query,
                "range":{"startSeed":lease.start,"endSeedExclusive":lease.end}}
        })
    }

    pub fn ready_slots(
        &mut self,
        local: &mut Stats,
        workers: usize,
        quarantined: &mut HashMap<String, &'static str>,
    ) -> Vec<(String, usize)> {
        let mut slots = Vec::new();
        if !self.local {
            local.error = None;
        } else if local.error.is_none() {
            slots.push((super::LOCAL.to_owned(), workers));
        }
        for peer in &mut self.peers {
            if !peer.enabled {
                quarantined.remove(&peer.id);
                peer.stats.error = None;
            } else if let Some(&reason) = quarantined.get(&peer.id) {
                peer.stats.error = Some(reason);
            } else if !peer.online {
                peer.stats.error = None;
            } else if peer.stats.error.is_none() {
                slots.push((peer.id.clone(), peer.workers.min(MAX_REMOTE_SLOTS)));
            }
        }
        slots
    }

    pub fn publish(&mut self, active: &HashMap<&str, usize>, local: &mut Stats, now: Instant) {
        self.waiting = active.is_empty();
        local.active = active.get(super::LOCAL).copied().unwrap_or(0);
        local.sample(now);
        self.local_rate = local.rate;
        self.error = local.error;
        self.rate = local.rate;
        for peer in &mut self.peers {
            peer.stats.active = active.get(peer.id.as_str()).copied().unwrap_or(0);
            peer.stats.sample(now);
            self.rate += peer.stats.rate;
        }
    }

    pub fn configure_command(
        &self,
        id: &str,
        name: Option<String>,
        workers: Option<usize>,
        enabled: Option<bool>,
    ) -> Option<serde_json::Value> {
        let peer = self.peers.iter().find(|p| p.id == id)?;
        // Forward only the fields edited. Other changes may still be
        // waiting for a roster update from the same connection.
        let mut edit = serde_json::json!({"type":"configure", "id":id});
        if let Some(name) = name {
            if !valid_name(name.trim()) {
                return None;
            }
            edit["name"] = serde_json::json!(name.trim());
        }
        if let Some(workers) = workers {
            if !(1..=peer.capacity).contains(&workers) {
                return None;
            }
            edit["workers"] = serde_json::json!(workers);
        }
        if let Some(enabled) = enabled {
            edit["enabled"] = serde_json::json!(enabled);
        }
        Some(edit)
    }

    pub fn set_error(&mut self, id: &str, local: &mut Stats, reason: &'static str) {
        let stats = if id == super::LOCAL {
            Some(local)
        } else {
            self.peers
                .iter_mut()
                .find(|p| p.id == id)
                .map(|p| &mut p.stats)
        };
        if let Some(stats) = stats {
            stats.error = Some(reason);
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}
