//! Bounded multi-threaded packet execution for the native Seed Guild volunteer.

use crate::scan::Match;
use crate::screening::Screening;
use crate::wire::valid_query_size;
use shpd_seedfinder_core::{feasibility::QueryPlan, json_query, seed::TOTAL_SEEDS};
use std::{
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

mod packet;
mod runner;
use packet::Packet;
pub(crate) use runner::PacketRunner;

const MAX_REQUIREMENTS: usize = 64;
pub(crate) const MAX_POOL_PACKET_SEEDS: u64 = 2_097_152;
pub(crate) const MAX_PACKET_MATCHES: usize = 256;
const PACKET_WATCHDOG: Duration = Duration::from_secs(120);

pub(crate) enum PacketOutcome {
    Done {
        job_id: String,
        lease_id: u64,
        from: u64,
        to: u64,
        elapsed_ms: u64,
        matches: Vec<Match>,
    },
    Failed {
        job_id: String,
        lease_id: u64,
    },
}

pub(crate) fn valid_packet_range(from: u64, to: u64) -> bool {
    from < to && to <= TOTAL_SEEDS && to - from <= MAX_POOL_PACKET_SEEDS
}

/// Scans one packet on all workers. Returns the end of the scanned prefix and
/// every match in it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_packet(
    query_json: &str,
    from: u64,
    to: u64,
    workers: usize,
    screening: Option<&Screening>,
    cancel: &AtomicBool,
    watchdog: Duration,
) -> Result<(u64, Vec<Match>), ()> {
    if !valid_query_size(query_json) || !valid_packet_range(from, to) {
        return Err(());
    }
    let query = json_query::decode_unvalidated(query_json).map_err(|_| ())?;
    if query.requirements.len() > MAX_REQUIREMENTS || query.validate().is_err() {
        return Err(());
    }
    let plan = QueryPlan::analyze(&query);
    if plan.is_unsatisfiable() {
        return Ok((to, Vec::new()));
    }
    let gpu = screening.and_then(|screening| screening.open(query_json, &query, from));
    let count = usize::try_from((to - from).min(workers.max(1) as u64)).unwrap_or(1);
    let packet = Packet::new(from..to, count, gpu, cancel, Instant::now() + watchdog);
    thread::scope(|scope| {
        let handles: Vec<_> = (0..count)
            .map(|_| {
                thread::Builder::new()
                    .spawn_scoped(scope, || packet.work(&query, &plan))
                    .map_err(|_| packet.fail())
            })
            .collect::<Result<_, _>>()?;
        for handle in handles {
            handle.join().map_err(|_| ())??;
        }
        Ok::<_, ()>(())
    })?;
    packet.finish()
}

#[cfg(test)]
mod tests;
