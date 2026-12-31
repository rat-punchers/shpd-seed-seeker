use super::{PoolStats, sanitize_remote_text, valid_job_id};
use crate::pool_cache::{QueryCache, ServerEvent};
use crate::pool_scan::{PacketOutcome, PacketRunner};
use crate::transport::{self, Fault, Socket};
use serde_json::json;

pub(super) fn flush_completed(
    socket: &mut Socket,
    runner: &mut PacketRunner,
    stats: &mut PoolStats,
    on_stats: &mut impl FnMut(&PoolStats),
) -> Result<(), Fault> {
    let Some(outcome) = runner.try_recv() else {
        return Ok(());
    };
    let frame = match outcome {
        PacketOutcome::Done {
            job_id,
            lease_id,
            from,
            to,
            elapsed_ms,
            matches,
        } => {
            let tested = to - from;
            stats.tested += tested;
            stats.packets += 1;
            stats.matches += matches.len() as u64;
            #[allow(clippy::cast_precision_loss)]
            {
                stats.rate = (tested as f64) * 1000.0 / (elapsed_ms.max(1) as f64);
            }
            on_stats(stats);
            json!({
                "type": "done", "jobId": job_id, "leaseId": lease_id,
                "from": from, "to": to, "elapsedMs": elapsed_ms, "matches": matches
            })
        }
        PacketOutcome::Failed { job_id, lease_id } => {
            json!({"type": "failed", "jobId": job_id, "leaseId": lease_id})
        }
    };
    transport::send(socket, frame.to_string())
}

pub(super) fn handle_event(
    socket: &mut Socket,
    ev: ServerEvent,
    queries: &mut QueryCache,
    runner: &mut PacketRunner,
    stats: &mut PoolStats,
    on_stats: &mut impl FnMut(&PoolStats),
) -> Result<(), Fault> {
    match ev {
        ServerEvent::Welcome {
            volunteers,
            searches,
        } => {
            stats.volunteers = volunteers;
            stats.searches = searches;
            stats.state = if searches > 0 { "working" } else { "standby" };
            on_stats(stats);
        }
        ServerEvent::Idle { volunteers } => {
            stats.volunteers = volunteers;
            stats.searches = 0;
            stats.state = "standby";
            stats.rate = 0.0;
            on_stats(stats);
        }
        ServerEvent::Cancel { job_id } => {
            if !valid_job_id(&job_id) {
                return Err(Fault::Offline);
            }
            queries.remove(&job_id);
            runner.cancel_job(&job_id);
            stats.rate = 0.0;
            on_stats(stats);
        }
        ServerEvent::Error { message } => {
            stats.state = "reconnecting";
            stats.rate = 0.0;
            stats.error = Some(sanitize_remote_text(&message, 200));
            on_stats(stats);
            return Err(Fault::Offline);
        }
        ServerEvent::Work(mut work) => {
            let Some(query) = queries.resolve(&mut work, runner.active_job_id()) else {
                // Invalid identifiers must never be reflected back to the sender.
                if !valid_job_id(&work.job_id) || work.lease_id == 0 {
                    return Err(Fault::Offline);
                }
                let fail = json!({"type":"failed","jobId":work.job_id,"leaseId":work.lease_id});
                return transport::send(socket, fail.to_string());
            };
            runner
                .start(
                    work.job_id,
                    work.lease_id,
                    work.start_seed,
                    work.end_seed_exclusive,
                    query,
                )
                .map_err(|()| Fault::Offline)?;
            stats.state = "working";
            on_stats(stats);
        }
    }
    Ok(())
}
