//! An ordered WebSocket session with open enrollment and bounded retries.
//! The controller alone owns checkpoints. No work survives a broken socket.

use crate::transport::{
    Fault, INTERRUPTED, INVALID, Socket, TIMEOUT, connect, jittered, read, send,
};
use crate::{
    Control,
    scan::{CLOUD_FLUSH_INTERVAL, LOCAL_FLUSH_INTERVAL, Pool},
    screening::Screening,
    wire::{Event, JoinTarget, Peer},
};
use std::time::{Duration, Instant};

const CLOUD_PING_INTERVAL: Duration = Duration::from_secs(12);
const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(60);
const MAX_PRE_HANDSHAKE_RETRIES: u32 = 10;

struct Session {
    pool: Pool,
    peer: Option<Peer>,
    sampled: Instant,
    count: u64,
}

fn helper_pool(target: &JoinTarget) -> Pool {
    let flush = if target.is_cloud() {
        CLOUD_FLUSH_INTERVAL
    } else {
        LOCAL_FLUSH_INTERVAL
    };
    Pool::for_helper(target.capacity, flush, Screening::new(target.capacity))
}

impl Session {
    fn event(
        &mut self,
        event: Event,
        target: &mut JoinTarget,
        socket: &mut Socket,
    ) -> Result<(), Fault> {
        match event {
            Event::Paired { peer, token } if self.peer.is_none() && peer.valid(target.capacity) => {
                target.paired(token).map_err(|()| Fault::End(INVALID))?;
                // Pin the negotiated limit for settings, stops and future resumes.
                if peer.capacity != target.capacity {
                    target.capacity = peer.capacity;
                    self.pool = helper_pool(target);
                }
                self.pool.set_workers(peer.workers);
                self.peer = Some(peer);
            }
            Event::Settings { peer }
                if self
                    .peer
                    .as_ref()
                    .is_some_and(|current| current.id == peer.id)
                    && peer.capacity == target.capacity
                    && peer.valid(target.capacity) =>
            {
                self.pool.set_workers(peer.workers);
                self.pool.limit(if peer.enabled { peer.workers } else { 0 });
                self.peer = Some(peer);
            }
            Event::Stop { slot }
                if self.peer.is_some() && slot.is_none_or(|index| index < target.capacity) =>
            {
                self.pool.stop(slot);
            }
            Event::Scan(task) if self.peer.as_ref().is_some_and(|peer| task.valid(peer)) => {
                let job = task.job;
                if self.pool.start(task).is_err() {
                    send(
                        socket,
                        serde_json::json!({"type":"failed","job":job}).to_string(),
                    )?;
                }
            }
            Event::Scan(task) if self.peer.is_some() => {
                if (-9_007_199_254_740_991..0).contains(&task.job) {
                    send(
                        socket,
                        serde_json::json!({"type":"failed","job":task.job}).to_string(),
                    )?;
                }
            }
            _ => return Err(Fault::End(INVALID)),
        }
        Ok(())
    }

    fn publish(&mut self, control: &Control, now: Instant) {
        let Some(peer) = &self.peer else { return };
        let mut view = control.view();
        view.name.clone_from(&peer.name);
        view.capacity = peer.capacity;
        view.workers = peer.workers;
        view.active = self.pool.active();
        let next = if !peer.enabled {
            "disabled"
        } else if view.active > 0 {
            "searching"
        } else {
            "ready"
        };
        let reset = next != "searching" || view.state != "searching";
        view.state = next;
        let elapsed = now.duration_since(self.sampled);
        if reset || elapsed >= Duration::from_secs(1) {
            #[allow(clippy::cast_precision_loss)]
            // Only a one-second delta, not the cumulative count.
            let rate = if reset {
                0.0
            } else {
                (view.tested - self.count) as f64 / elapsed.as_secs_f64()
            };
            view.rate = rate;
            self.count = view.tested;
            self.sampled = now;
        }
    }
}

fn serve(control: &Control, target: &mut JoinTarget, handshaked: &mut bool) -> Result<(), Fault> {
    let mut socket = connect(&target.url, Duration::from_millis(50))?;
    if control.stopped() {
        return Ok(());
    }
    send(&mut socket, target.hello())?;
    let is_cloud = target.is_cloud();
    let mut session = Session {
        pool: helper_pool(target),
        peer: None,
        sampled: Instant::now(),
        count: control.view().tested,
    };
    let mut last = Instant::now();
    let mut last_ping = Instant::now();
    while !control.stopped() {
        if last.elapsed() > TIMEOUT {
            return Err(Fault::Offline);
        }
        // Cloud rooms use Cloudflare edge auto-response for client "ping" -> "pong"
        // so idle sockets refresh `last` at 0 DO cost instead of timing out at 20s.
        if is_cloud && last_ping.elapsed() >= CLOUD_PING_INTERVAL {
            send(&mut socket, "ping")?;
            last_ping = Instant::now();
        }
        // A busy scan cannot starve incoming stops or settings.
        for _ in 0..2 * target.capacity {
            let Some(update) = session.pool.next() else {
                break;
            };
            send(&mut socket, update.message)?;
            let mut view = control.view();
            view.tested += update.tested;
            view.matches += update.matches;
        }
        session.publish(control, Instant::now());
        match read(&mut socket) {
            Ok(event) => {
                last = Instant::now();
                if let Some(event) = event {
                    session.event(event, target, &mut socket)?;
                    *handshaked = true;
                }
            }
            Err(Fault::Timeout) => {}
            Err(error) => return Err(error),
        }
    }
    session.pool.stop(None);
    let _ = send(&mut socket, r#"{"type":"leave"}"#);
    let _ = socket.close(None);
    Ok(())
}

pub(crate) fn run(control: &Control, mut target: JoinTarget) -> &'static str {
    let mut delay = Duration::from_millis(500);
    let mut consecutive_pre_handshake = 0_u32;
    let started = Instant::now();
    while !control.stopped() {
        let connected = Instant::now();
        let mut handshaked = false;
        match serve(control, &mut target, &mut handshaked) {
            Ok(()) => break,
            Err(Fault::End(message)) => return message,
            Err(Fault::Offline | Fault::Timeout) => {
                if !handshaked {
                    consecutive_pre_handshake = consecutive_pre_handshake.saturating_add(1);
                    if !target.is_paired()
                        && (started.elapsed() > TIMEOUT
                            || consecutive_pre_handshake >= MAX_PRE_HANDSHAKE_RETRIES)
                    {
                        return INTERRUPTED;
                    }
                }
                let mut view = control.view();
                view.state = "reconnecting";
                view.active = 0;
                view.rate = 0.0;
            }
        }
        if handshaked && connected.elapsed() >= TIMEOUT {
            delay = Duration::from_millis(500);
            consecutive_pre_handshake = 0;
        }
        std::thread::park_timeout(jittered(delay));
        delay = (2 * delay).min(MAX_RECONNECT_DELAY);
    }
    INTERRUPTED
}

#[cfg(test)]
mod tests {
    use super::{Control, Duration, Instant, Pool, Session};
    use crate::Snapshot;

    #[test]
    fn disabling_or_finishing_resets_the_rate_and_searching_starts_a_fresh_sample() {
        let start = Instant::now();
        let peer = serde_json::json!({
            "id":"p1","kind":"native","name":"Desk","capacity":1,"workers":1,
            "enabled":true,"online":true
        });
        let mut session = Session {
            pool: Pool::new(1),
            peer: Some(serde_json::from_value(peer).unwrap()),
            sampled: start,
            count: 0,
        };
        let control = Control {
            stopped: false.into(),
            view: Snapshot::idle().into(),
        };
        session.pool.mark_active_for_test(0, 1);
        session.publish(&control, start);
        assert_eq!(control.view().state, "searching");
        assert!(control.view().rate.abs() < f64::EPSILON);

        control.view().tested = 20;
        session.publish(&control, start + Duration::from_secs(1));
        assert!((control.view().rate - 20.0).abs() < f64::EPSILON);

        // Becoming ready (active == 0) immediately resets rate to 0.0.
        session.pool.stop(Some(0));
        session.publish(&control, start + Duration::from_millis(1200));
        assert_eq!(control.view().state, "ready");
        assert!(control.view().rate.abs() < f64::EPSILON);

        // Resuming search starts a fresh rate window.
        session.pool.mark_active_for_test(0, 2);
        session.publish(&control, start + Duration::from_millis(1500));
        assert_eq!(control.view().state, "searching");
        assert!(control.view().rate.abs() < f64::EPSILON);

        control.view().tested = 27;
        session.peer.as_mut().unwrap().enabled = false;
        session.publish(&control, start + Duration::from_millis(2500));
        assert_eq!(control.view().state, "disabled");
        assert!(control.view().rate.abs() < f64::EPSILON);
        assert_eq!(session.count, 27);

        session.peer.as_mut().unwrap().enabled = true;
        session.publish(&control, start + Duration::from_secs(10));
        assert_eq!(control.view().state, "searching");
        assert!(control.view().rate.abs() < f64::EPSILON);
        control.view().tested = 32;
        session.publish(&control, start + Duration::from_secs(11));
        assert!((control.view().rate - 5.0).abs() < f64::EPSILON);
    }
}
