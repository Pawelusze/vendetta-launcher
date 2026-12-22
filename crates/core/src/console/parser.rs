use serde::Serialize;

const CDATA_END: &str = "]]>";
const MESSAGE_START: &str = "<log4j:Message><![CDATA[";
const THROWABLE_START: &str = "<log4j:Throwable><![CDATA[";
const EVENT_START: &str = "<log4j:Event";
const EVENT_END: &str = "</log4j:Event";
const CLOCK_LENGTH: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Debug,
    #[default]
    Info,
    Warn,
    Error,
}

#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    pub timestamp: Option<u64>,
    pub time: Option<String>,
    pub level: Level,
    pub source: String,
    pub message: String,
}

#[derive(Default)]
pub struct LogParser {
    pending: Option<Entry>,
    in_text: bool,
}

impl LogParser {
    pub fn feed(&mut self, raw: &str) -> Option<Entry> {
        let line = raw.trim_end_matches('\r');
        if self.in_text {
            self.append(line);
            return None;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with(EVENT_START) {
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
            if trimmed.starts_with(EVENT_END) {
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
        let end = text.find(CDATA_END);
        entry.message.push_str(&text[..end.unwrap_or(text.len())]);
        entry.message.push('\n');
        if end.is_some() {
            self.in_text = false;
        }
    }
}

fn finish(mut entry: Entry) -> Entry {
    entry.message.truncate(entry.message.trim_end().len());
    entry
}

fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = line;
    while let Some(pos) = rest.find(name) {
        let after = &rest[pos + name.len()..];
        if let Some(value_start) = after.strip_prefix("=\"") {
            let end = value_start.find('"')?;
            return Some(&value_start[..end]);
        }
        rest = after;
    }
    None
}

fn normalize_level(level: &str) -> Level {
    let is = |names: &[&str]| names.iter().any(|name| level.eq_ignore_ascii_case(name));
    if is(&["WARN", "WARNING"]) {
        Level::Warn
    } else if is(&["ERROR", "FATAL", "SEVERE"]) {
        Level::Error
    } else if is(&["DEBUG", "TRACE"]) {
        Level::Debug
    } else {
        Level::Info
    }
}

fn parse_plain(line: &str) -> Entry {
    if let Some((time, rest)) = bracketed(line)
        && time.len() == CLOCK_LENGTH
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
        level: if failing { Level::Error } else { Level::Info },
        message: line.to_owned(),
        ..Entry::default()
    }
}

fn bracketed(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix('[')?;
    let end = inner.find(']')?;
    Some((&inner[..end], &inner[end + 1..]))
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
        assert_eq!(entries[0].level, Level::Warn);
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
        assert_eq!(entries[0].level, Level::Error);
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
    fn keeps_unstructured_lines() {
        let entries = collect("Exception in thread main\nhello\n");
        assert_eq!(entries[0].level, Level::Error);
        assert_eq!(entries[1].level, Level::Info);
    }
}
