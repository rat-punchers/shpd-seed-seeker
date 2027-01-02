//! Keeps progress reports plausible for the host that receives them.
//!
//! Rooms disconnect a helper whose lease covers many seeds without a match at
//! more than 5M seeds/s, and the Seed Guild server locks a volunteer out for
//! an hour when a packet does. A GPU passes both limits easily, and so does a
//! CPU on a cheap query, so reports wait until they stay clearly below.

use crate::ranges::MIN_VELOCITY_CHECK_SEEDS;
use std::time::{Duration, Instant};

/// A fifth below the 5M seeds/s limit. Our clock starts when work arrives, so
/// the host always sees more time than we do, and the rest covers clock drift.
const MAX_SEEDS_PER_SEC: u64 = 4_000_000;
/// Covers coarse timestamps on the host, which weigh most on small leases.
const SLACK: Duration = Duration::from_millis(25);
const POLL: Duration = Duration::from_millis(5);

/// The least time a host should see between assigning work and hearing that
/// `seeds` of it are done.
pub(crate) fn min_elapsed(seeds: u64) -> Duration {
    if seeds < MIN_VELOCITY_CHECK_SEEDS {
        return Duration::ZERO;
    }
    SLACK + Duration::from_micros(seeds.saturating_mul(1_000_000) / MAX_SEEDS_PER_SEC)
}

/// Sleeps until `seeds` may be reported. Returns `false` once `cancelled`.
pub(crate) fn wait(received: Instant, seeds: u64, cancelled: impl Fn() -> bool) -> bool {
    let earliest = received + min_elapsed(seeds);
    loop {
        if cancelled() {
            return false;
        }
        let left = earliest.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        std::thread::sleep(left.min(POLL));
    }
}

#[cfg(test)]
mod tests {
    use super::{min_elapsed, wait};
    use crate::pool_scan::MAX_POOL_PACKET_SEEDS;
    use crate::ranges::{MAX_REMOTE_LEASE_SIZE, MAX_REMOTE_SEEDS_PER_SEC};
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    #[test]
    fn every_size_stays_a_fifth_below_the_host_limit() {
        let mut seeds = 1;
        while seeds <= MAX_POOL_PACKET_SEEDS {
            for n in [seeds, seeds + 1, 2 * seeds - 1] {
                // Hosts count whole milliseconds and treat zero as one.
                let ms = min_elapsed(n).as_millis().max(1);
                assert!(u128::from(n) * 1_000 <= u128::from(MAX_REMOTE_SEEDS_PER_SEC) * ms);
                if n >= 4_096 {
                    assert!(u128::from(n) * 1_000 <= 4_000_000 * ms, "{n} in {ms} ms");
                }
            }
            seeds *= 2;
        }
        // The full lease must still be worth having.
        assert!(min_elapsed(MAX_REMOTE_LEASE_SIZE) < Duration::from_millis(300));
    }

    #[test]
    fn waits_out_the_limit_and_stops_when_cancelled() {
        let now = Instant::now();
        assert!(wait(now, 65_536, || false));
        assert!(now.elapsed() >= min_elapsed(65_536));

        let polls = Cell::new(0);
        let now = Instant::now();
        assert!(!wait(now, u64::from(u32::MAX), || {
            polls.set(polls.get() + 1);
            polls.get() > 3
        }));
        assert!(now.elapsed() < Duration::from_secs(2));
    }
}
