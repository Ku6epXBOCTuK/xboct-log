use std::sync::atomic::{AtomicI64, Ordering};

static LAST_MILLIS: AtomicI64 = AtomicI64::new(0);

fn format_millis(millis: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(millis)
        .expect("timestamp in range")
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn reserve_millis(min_millis: i64) -> i64 {
    let real = chrono::Utc::now().timestamp_millis();
    let mut candidate = real.max(min_millis);
    loop {
        let last = LAST_MILLIS.load(Ordering::Relaxed);
        let next = candidate.max(last + 1);
        match LAST_MILLIS.compare_exchange(last, next, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(_) => {
                candidate = real.max(min_millis);
            }
        }
    }
}

pub fn now_iso() -> String {
    format_millis(reserve_millis(i64::MIN))
}

pub fn monotonic_now_iso(floor: &str) -> String {
    let min_millis = chrono::DateTime::parse_from_rfc3339(floor)
        .ok()
        .map(|parsed| parsed.timestamp_millis().saturating_add(1))
        .unwrap_or(i64::MIN);
    format_millis(reserve_millis(min_millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn millis(value: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(value)
            .expect("rfc3339")
            .timestamp_millis()
    }

    #[test]
    fn now_iso_is_monotonic() {
        let first = now_iso();
        let second = now_iso();
        assert!(millis(&second) > millis(&first));
    }

    #[test]
    fn monotonic_now_iso_advances_past_floor() {
        let floor = "2099-01-01T00:00:00.000Z";
        let next = monotonic_now_iso(floor);
        assert!(millis(&next) > millis(floor));
    }

    #[test]
    fn monotonic_now_iso_advances_global_clock() {
        let floor = "2099-01-01T00:00:00.000Z";
        let bumped = monotonic_now_iso(floor);
        let next = now_iso();
        assert!(millis(&next) > millis(&bumped));
    }
}
