use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, SeekFrom};
use tokio::sync::broadcast;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use crate::core::events::CoreEvent;

const CAPACITY: usize = 6000;
const POLL_INTERVAL: Duration = Duration::from_millis(120);
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(960);
const MAX_TICK_READ: u64 = 256 * 1024;
const CDATA_END: &str = "]]>";
const TOKEN_HIDDEN: &str = "<token_hidden>";
const IP_HIDDEN: &str = "<ip_hidden>";
const SHORTEST_SECRET: usize = 16;
const LOOPBACK_V6: &str = "::1";
const MESSAGE_START: &str = "<log4j:Message><![CDATA[";
const THROWABLE_START: &str = "<log4j:Throwable><![CDATA[";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLine {
    pub id: u64,
    pub timestamp: Option<u64>,
    pub time: Option<String>,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Default, PartialEq)]
struct Entry {
    timestamp: Option<u64>,
    time: Option<String>,
    level: String,
    source: String,
    message: String,
}

#[derive(Default)]
struct LogParser {
    pending: Option<Entry>,
    in_text: bool,
}

impl LogParser {
    fn feed(&mut self, raw: &str) -> Option<Entry> {
        let line = raw.trim_end_matches('\r');
        if self.in_text {
            self.append(line);
            return None;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("<log4j:Event") {
            self.pending = Some(Entry {
                timestamp: attribute(trimmed, "timestamp").and_then(|value| value.parse().ok()),
                time: None,
                level: normalize_level(attribute(trimmed, "level").unwrap_or("INFO")),
                source: attribute(trimmed, "logger").unwrap_or_default().to_owned(),
                message: String::new(),
            });
            return None;
        }
        if self.pending.is_some() {
            if trimmed.starts_with("</log4j:Event") {
                return self.pending.take().map(finish);
            }
            if let Some(text) = trimmed
                .strip_prefix(MESSAGE_START)
                .or_else(|| trimmed.strip_prefix(THROWABLE_START))
            {
                self.in_text = true;
                self.append(text);
            }
            return None;
        }
        (!trimmed.is_empty()).then(|| parse_plain(line))
    }

    fn append(&mut self, text: &str) {
        let Some(entry) = self.pending.as_mut() else {
            self.in_text = false;
            return;
        };
        match text.find(CDATA_END) {
            Some(end) => {
                entry.message.push_str(&text[..end]);
                entry.message.push('\n');
                self.in_text = false;
            }
            None => {
                entry.message.push_str(text);
                entry.message.push('\n');
            }
        }
    }
}

fn finish(mut entry: Entry) -> Entry {
    entry.message.truncate(entry.message.trim_end().len());
    entry
}

fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("{name}=\"");
    let start = line.find(&marker)? + marker.len();
    let end = line[start..].find('"')?;
    Some(&line[start..start + end])
}

fn normalize_level(level: &str) -> String {
    match level.to_ascii_uppercase().as_str() {
        "WARN" | "WARNING" => "warn",
        "ERROR" | "FATAL" | "SEVERE" => "error",
        "DEBUG" | "TRACE" => "debug",
        _ => "info",
    }
    .to_owned()
}

fn parse_plain(line: &str) -> Entry {
    if let Some((time, rest)) = bracketed(line)
        && time.len() == 8
        && let Some((thread, rest)) = bracketed(rest.trim_start())
        && let Some((source, level)) = thread.rsplit_once('/')
    {
        let rest = rest.trim_start();
        let (source, message) = match bracketed(rest) {
            Some((logger, tail)) => (logger, tail),
            None => (source, rest),
        };
        return Entry {
            timestamp: None,
            time: Some(time.to_owned()),
            level: normalize_level(level),
            source: source.to_owned(),
            message: message.trim_start_matches(':').trim_start().to_owned(),
        };
    }
    let failing = line.contains("Exception") || line.starts_with('\t') || line.contains("ERROR");
    Entry {
        level: if failing { "error" } else { "info" }.to_owned(),
        message: line.to_owned(),
        ..Entry::default()
    }
}

fn bracketed(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix('[')?;
    let end = inner.find(']')?;
    Some((&inner[..end], &inner[end + 1..]))
}

fn is_address_char(character: char) -> bool {
    character.is_ascii_hexdigit() || matches!(character, ':' | '.')
}

fn is_ipv4(text: &str) -> bool {
    if text.starts_with("127.") || text == "0.0.0.0" {
        return false;
    }
    let mut count = 0;
    for part in text.split('.') {
        count += 1;
        if count > 4
            || !(1..=3).contains(&part.len())
            || !part.bytes().all(|byte| byte.is_ascii_digit())
            || part.parse::<u16>().is_err_and(|_| true)
            || part.parse::<u16>().is_ok_and(|octet| octet > 255)
        {
            return false;
        }
    }
    count == 4
}

fn is_ipv6(text: &str) -> bool {
    let colons = text.matches(':').count();
    text != LOOPBACK_V6
        && text.len() > 2
        && !text.contains('.')
        && colons >= 2
        && (text.contains("::") || colons == 7)
        && text
            .split(':')
            .all(|group| group.len() <= 4 && group.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn masked(run: &str) -> Option<String> {
    let trimmed = run.trim_end_matches(['.', ':']);
    let tail = &run[trimmed.len()..];
    if is_ipv6(trimmed) {
        return Some(format!("{IP_HIDDEN}{tail}"));
    }
    let (host, port) = trimmed.split_once(':').unwrap_or((trimmed, ""));
    let port_is_valid = port.is_empty() || port.bytes().all(|byte| byte.is_ascii_digit());
    if !is_ipv4(host) || !port_is_valid {
        return None;
    }
    let separator = if port.is_empty() { "" } else { ":" };
    Some(format!("{IP_HIDDEN}{separator}{port}{tail}"))
}

fn mask_addresses(text: &str) -> Cow<'_, str> {
    let joins_word = |character: Option<char>| {
        character.is_some_and(|value| value.is_alphanumeric() || matches!(value, '_' | '-'))
    };
    let mut output: Option<String> = None;
    let mut copied = 0;
    let mut offset = 0;
    let mut previous = None;
    while let Some(rel_start) = text[offset..].find(is_address_char) {
        let start = offset + rel_start;
        let length = text[start..]
            .find(|character| !is_address_char(character))
            .unwrap_or(text.len() - start);
        let run = &text[start..start + length];
        let before = text[offset..start].chars().next_back().or(previous);
        let after = text[start + length..].chars().next();
        if !joins_word(before)
            && !joins_word(after)
            && let Some(replacement) = masked(run)
        {
            let buf = output.get_or_insert_with(|| String::with_capacity(text.len()));
            buf.push_str(&text[copied..start]);
            buf.push_str(&replacement);
            copied = start + length;
        }
        previous = run.chars().next_back();
        offset = start + length;
    }
    match output {
        Some(mut buf) => {
            buf.push_str(&text[copied..]);
            Cow::Owned(buf)
        }
        None => Cow::Borrowed(text),
    }
}

fn scrub_message(secret: Option<&str>, message: String) -> String {
    let message = match secret.filter(|secret| secret.len() >= SHORTEST_SECRET) {
        Some(secret) if message.contains(secret) => message.replace(secret, TOKEN_HIDDEN),
        _ => message,
    };
    match mask_addresses(&message) {
        Cow::Borrowed(_) => message,
        Cow::Owned(masked) => masked,
    }
}

pub struct Console {
    events: broadcast::Sender<CoreEvent>,
    buffers: Mutex<HashMap<String, VecDeque<ConsoleLine>>>,
    target: Mutex<Option<String>>,
    secrets: Mutex<HashMap<String, String>>,
    next_id: AtomicU64,
}

impl Console {
    pub fn new(events: broadcast::Sender<CoreEvent>) -> Self {
        Self {
            events,
            buffers: Mutex::default(),
            target: Mutex::default(),
            secrets: Mutex::default(),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn target(&self) -> Option<String> {
        self.target
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub fn set_target(&self, instance: String) {
        *self
            .target
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(instance.clone());
        let _ = self.events.send(CoreEvent::ConsoleTarget { instance });
    }

    pub fn lines(&self, instance: &str) -> Vec<ConsoleLine> {
        self.buffers
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(instance)
            .map(|buffer| buffer.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self, instance: &str) {
        self.buffers
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(instance);
    }

    pub fn protect(&self, instance: &str, secret: &str) {
        self.secrets
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(instance.to_owned(), secret.to_owned());
    }

    pub fn unprotect(&self, instance: &str) {
        self.secrets
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(instance);
    }

    pub fn forget(&self, instance: &str) {
        self.clear(instance);
        self.unprotect(instance);
    }

    pub fn reset(&self, instance: &str) {
        self.clear(instance);
        if self.target().as_deref() == Some(instance) {
            let _ = self.events.send(CoreEvent::ConsoleTarget {
                instance: instance.to_owned(),
            });
        }
    }

    pub async fn follow(self: Arc<Self>, instance: String, path: PathBuf, stop: CancellationToken) {
        let mut parser = LogParser::default();
        let mut offset = 0u64;
        let mut partial = Vec::new();
        let mut handle: Option<File> = None;
        let mut wait = POLL_INTERVAL;
        loop {
            let last_pass = stop.is_cancelled();
            let grew = self
                .drain(
                    &instance,
                    &path,
                    &mut handle,
                    &mut parser,
                    &mut offset,
                    &mut partial,
                )
                .await;
            if last_pass {
                if !grew {
                    return;
                }
                continue;
            }
            wait = if grew {
                POLL_INTERVAL
            } else {
                (wait * 2).min(IDLE_POLL_INTERVAL)
            };
            tokio::select! {
                () = sleep(wait) => {}
                () = stop.cancelled() => {}
            }
        }
    }

    async fn drain(
        &self,
        instance: &str,
        path: &PathBuf,
        handle: &mut Option<File>,
        parser: &mut LogParser,
        offset: &mut u64,
        partial: &mut Vec<u8>,
    ) -> bool {
        if handle.is_none() {
            let Ok(opened) = File::open(path).await else {
                return false;
            };
            *handle = Some(opened);
        }
        let Some(file) = handle.as_mut() else {
            return false;
        };
        let Ok(meta) = file.metadata().await else {
            *handle = None;
            return false;
        };
        if meta.len() < *offset {
            *offset = 0;
            partial.clear();
            if file.seek(SeekFrom::Start(0)).await.is_err() {
                *handle = None;
                return false;
            }
        }
        if meta.len() == *offset {
            return false;
        }
        let mut chunk = Vec::new();
        let read = match file.take(MAX_TICK_READ).read_to_end(&mut chunk).await {
            Ok(read) => read,
            Err(_) => {
                *handle = None;
                return false;
            }
        };
        if read == 0 {
            return false;
        }
        *offset += read as u64;
        partial.extend_from_slice(&chunk);

        let Some(last_break) = partial.iter().rposition(|byte| *byte == b'\n') else {
            return true;
        };
        let complete: Vec<u8> = partial.drain(..=last_break).collect();
        let text = String::from_utf8_lossy(&complete);
        let secret = self
            .secrets
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(instance)
            .cloned();
        let secret_ref = secret.as_deref();
        let lines: Vec<ConsoleLine> = text
            .lines()
            .filter_map(|line| parser.feed(line))
            .map(|entry| ConsoleLine {
                id: self.next_id.fetch_add(1, Ordering::Relaxed),
                timestamp: entry.timestamp,
                time: entry.time,
                level: entry.level,
                source: entry.source,
                message: scrub_message(secret_ref, entry.message),
            })
            .collect();
        if lines.is_empty() {
            return true;
        }
        {
            let mut buffers = self
                .buffers
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let buffer = buffers.entry(instance.to_owned()).or_default();
            buffer.extend(lines.iter().cloned());
            let excess = buffer.len().saturating_sub(CAPACITY);
            buffer.drain(..excess);
        }
        let _ = self.events.send(CoreEvent::ConsoleLines {
            instance: instance.to_owned(),
            lines,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(log: &str) -> Vec<Entry> {
        let mut parser = LogParser::default();
        log.lines().filter_map(|line| parser.feed(line)).collect()
    }

    #[test]
    fn reads_log4j_events_with_multiline_messages() {
        let entries = collect(concat!(
            "<log4j:Event logger=\"FabricLoader\" timestamp=\"1794153454126\" level=\"WARN\" thread=\"main\">\n",
            "  <log4j:Message><![CDATA[Loading 57 mods:\n",
            "\t- fabric-api]]></log4j:Message>\n",
            "</log4j:Event>\n",
        ));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, "warn");
        assert_eq!(entries[0].source, "FabricLoader");
        assert_eq!(entries[0].timestamp, Some(1_794_153_454_126));
        assert_eq!(entries[0].message, "Loading 57 mods:\n\t- fabric-api");
    }

    #[test]
    fn appends_throwables_to_their_event() {
        let entries = collect(concat!(
            "<log4j:Event logger=\"x\" timestamp=\"1\" level=\"ERROR\" thread=\"t\">\n",
            "<log4j:Message><![CDATA[Failed]]></log4j:Message>\n",
            "<log4j:Throwable><![CDATA[java.lang.Boom\n",
            "\tat a.b]]></log4j:Throwable>\n",
            "</log4j:Event>\n",
        ));
        assert_eq!(entries[0].level, "error");
        assert_eq!(entries[0].message, "Failed\njava.lang.Boom\n\tat a.b");
    }

    #[test]
    fn reads_plain_forge_lines() {
        let entries =
            collect("[16:59:45] [Render thread/INFO] [minecraft/Minecraft]: Setting user: X\n");
        assert_eq!(entries[0].time.as_deref(), Some("16:59:45"));
        assert_eq!(entries[0].source, "minecraft/Minecraft");
        assert_eq!(entries[0].message, "Setting user: X");
    }

    #[test]
    fn hides_addresses_but_keeps_versions_and_times() {
        assert_eq!(
            mask_addresses("Connecting to 83.12.4.200, 25565"),
            "Connecting to <ip_hidden>, 25565"
        );
        assert_eq!(
            mask_addresses("/83.12.4.200:25565 ok"),
            "/<ip_hidden>:25565 ok"
        );
        assert_eq!(mask_addresses("[2001:db8::1] up"), "[<ip_hidden>] up");
        for kept in [
            "16:59:45 started",
            "fabric-api-0.92.2.1 loaded",
            "v1.2.3.4",
            "Minecraft 1.21.11",
            "bind 127.0.0.1",
            "::1 local",
            "added face deadbeef",
        ] {
            let result = mask_addresses(kept);
            assert!(matches!(result, Cow::Borrowed(_)));
            assert_eq!(result, kept);
        }
    }

    #[test]
    fn keeps_unstructured_lines() {
        let entries = collect("Exception in thread main\nhello\n");
        assert_eq!(entries[0].level, "error");
        assert_eq!(entries[1].level, "info");
    }
}
