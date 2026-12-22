use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    epoch_ms(SystemTime::now())
}

pub fn epoch_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
    })
}
