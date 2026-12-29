//! User-facing controller snapshot. The controller credential never enters it.

use crate::wire::valid_name;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
            && (1..=32).contains(&self.capacity)
            && (1..=self.capacity).contains(&self.workers)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Invite {
    pub link: String,
    pub expires_at: u64,
}

impl Invite {
    pub fn expired(&self) -> bool {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            >= Duration::from_millis(self.expires_at)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct View {
    pub state: &'static str,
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
    pub invite: Option<Invite>,
    pub peers: Vec<Peer>,
}

impl View {
    pub fn idle() -> Self {
        Self {
            state: "idle",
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
            invite: None,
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
        for peer in &mut self.peers {
            peer.stats.active = 0;
            peer.stats.sample(Instant::now());
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}
