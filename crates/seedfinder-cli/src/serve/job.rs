use std::num::NonZeroUsize;
use std::time::Instant;

use serde_json::{Value, json};
use shpd_seedfinder_core::{
    auto_trinkets::SeedRecipe, catalog::item, json_query, query::SearchQuery, results_export,
};
use shpd_seedfinder_session::{
    MAX_RESULTS, NativeSession, STATE_CANCELLED, STATE_COMPLETED, STATE_RUNNING,
};

pub(super) struct Job {
    pub query: SearchQuery,
    session: NativeSession,
    results: Vec<SeedRecipe>,
    started: Instant,
    elapsed: u64,
    tested: i64,
    state: &'static str,
}

impl Job {
    pub fn start(query: SearchQuery, workers: NonZeroUsize) -> Result<Self, String> {
        let session = NativeSession::production(query.clone(), Some(workers))
            .map_err(|e| format!("Could not start search: {e:?}"))?;
        Ok(Self {
            query,
            session,
            started: Instant::now(),
            elapsed: 0,
            tested: 0,
            results: Vec::new(),
            state: "Searching",
        })
    }

    pub fn running(&self) -> bool {
        matches!(self.state, "Searching" | "Stopping")
    }

    pub fn stop(&mut self) {
        if self.running() {
            self.state = "Stopping";
            self.session.cancel();
        }
    }

    pub fn refresh(&mut self) {
        if !self.running() {
            return;
        }
        // Read state first so terminal snapshots also include the last batch.
        let [state, tested, ..] = self.session.status();
        self.tested = tested;
        self.elapsed = self.started.elapsed().as_secs();
        let Ok(batch) = self.session.drain_recipes(MAX_RESULTS) else {
            self.session.cancel();
            self.state = "Failed";
            return;
        };
        self.results.extend(batch);
        self.state = match state {
            STATE_RUNNING => self.state,
            STATE_COMPLETED => "Complete",
            STATE_CANCELLED => "Stopped",
            _ => "Failed",
        };
    }

    pub fn export(&self) -> String {
        results_export::encode_recipes(&self.query, &self.results, env!("CARGO_PKG_VERSION"))
    }

    pub fn summary(&self, run: &str) -> Value {
        let first = self
            .query
            .requirements
            .first()
            .and_then(|r| r.item)
            .map(item);
        let target = first.map_or("Dungeon search", |i| i.display_name);
        let query = json_query::encode(&self.query);
        let challenges = query
            .get("challenges")
            .cloned()
            .unwrap_or_else(|| json!([]));
        let seeds = self
            .results
            .iter()
            .rev()
            .take(3)
            .map(|recipe| {
                let mut seed = json!({"code":recipe.seed.to_string()});
                if let Some(id) = recipe.trinket {
                    seed["trinket"] = json!(item(id).stable_id);
                }
                seed
            })
            .collect::<Vec<_>>();
        let tested = u64::try_from(self.tested).unwrap_or_default();
        let mut summary = json!({"run":run,"target":target,"depth":self.query.max_depth,
            "challenges":challenges,"tested":tested,"matches":self.results.len(),"seeds":seeds,
            "rate": if self.running() {tested/self.elapsed.max(1)} else {0},
            "phase":if self.running() {"searching"} else if self.state=="Complete" {"completed"} else {"paused"}
        });
        if let Some(i) = first {
            summary["item"] = json!(i.stable_id);
        }
        summary
    }

    pub fn snapshot(&self) -> Value {
        let gpu = self.session.gpu_status();
        json!({
            "state": self.state, "running": self.running(), "elapsed": self.elapsed,
            "tested": self.tested, "query": json_query::encode(&self.query),
            "gpu": format!("{:?}", gpu.state), "reason": gpu.reason.as_json_str(),
            "screened": gpu.screened,
            "matches": self.results.iter().map(|r|
                (r.seed.to_string(), r.trinket.map(|id| item(id).display_name))
            ).collect::<Vec<_>>(),
        })
    }
}
