use std::sync::Mutex;
use std::time::Duration;

use reqwest::header::HeaderMap;
use reqwest::{RequestBuilder, Response, StatusCode};
use tokio::sync::Semaphore;
use tokio::time::{Instant, sleep_until};

use crate::core::error::Result;

const MAX_PARALLEL: usize = 6;
const MAX_ATTEMPTS: u32 = 4;
const LOW_WATER: u64 = 10;
const LONGEST_PAUSE_SECS: u64 = 60;
const REMAINING: &str = "x-ratelimit-remaining";
const RESET: &str = "x-ratelimit-reset";

static SLOTS: Semaphore = Semaphore::const_new(MAX_PARALLEL);
static RESUME_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn header(headers: &HeaderMap, name: &str) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.parse().ok()
}

fn pause_after(status: StatusCode, remaining: Option<u64>, reset: Option<u64>) -> Option<Duration> {
    let limited = status == StatusCode::TOO_MANY_REQUESTS;
    let draining = remaining.is_some_and(|left| left < LOW_WATER);
    (limited || draining).then(|| {
        let seconds = reset
            .unwrap_or(u64::from(limited))
            .clamp(u64::from(limited), LONGEST_PAUSE_SECS);
        Duration::from_secs(seconds)
    })
}

fn hold_until(moment: Instant) {
    let mut resume = RESUME_AT
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if resume.is_none_or(|current| current < moment) {
        *resume = Some(moment);
    }
}

async fn wait_turn() {
    let moment = *RESUME_AT
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if let Some(moment) = moment {
        sleep_until(moment).await;
    }
}

pub async fn send(request: RequestBuilder) -> Result<Response> {
    let mut attempt = 1;
    loop {
        wait_turn().await;
        let response = {
            let _slot = SLOTS
                .acquire()
                .await
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            let cloned = request
                .try_clone()
                .ok_or_else(|| std::io::Error::other("request body cannot be cloned"))?;
            cloned.send().await?
        };
        let status = response.status();
        let headers = response.headers();
        if let Some(pause) = pause_after(status, header(headers, REMAINING), header(headers, RESET))
        {
            hold_until(Instant::now() + pause);
        }
        if status != StatusCode::TOO_MANY_REQUESTS || attempt == MAX_ATTEMPTS {
            return Ok(response.error_for_status()?);
        }
        attempt += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_only_when_the_budget_runs_out() {
        assert_eq!(pause_after(StatusCode::OK, Some(200), Some(30)), None);
        assert_eq!(
            pause_after(StatusCode::OK, Some(2), Some(7)),
            Some(Duration::from_secs(7))
        );
        assert_eq!(
            pause_after(StatusCode::TOO_MANY_REQUESTS, None, None),
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            pause_after(StatusCode::TOO_MANY_REQUESTS, Some(0), Some(9_999)),
            Some(Duration::from_secs(LONGEST_PAUSE_SECS))
        );
    }
}
