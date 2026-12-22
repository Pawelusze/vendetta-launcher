#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub color: Option<u32>,
    pub bold: bool,
}

fn legacy_color(ch: char) -> Option<u32> {
    match ch {
        '0' => Some(0x52525bff),
        '1' => Some(0x6b8ec9ff),
        '2' => Some(0x6ea87aff),
        '3' => Some(0x5fa3a8ff),
        '4' => Some(0xc96b6bff),
        '5' => Some(0x9c82c4ff),
        '6' => Some(0xc9965bff),
        '7' => Some(0xa1a1aaff),
        '8' => Some(0x71717aff),
        '9' => Some(0x84a7e0ff),
        'a' => Some(0x84bd90ff),
        'b' => Some(0x7cc0c4ff),
        'c' => Some(0xe08484ff),
        'd' => Some(0xc494c4ff),
        'e' => Some(0xdcc17eff),
        'f' => Some(0xe4e4e7ff),
        _ => None,
    }
}

const ANSI: [char; 8] = ['0', '4', '2', '6', '1', '5', '3', '7'];
const ANSI_BRIGHT: [char; 8] = ['8', 'c', 'a', 'e', '9', 'd', 'b', 'f'];

fn is_legacy_code(ch: char) -> bool {
    matches!(ch, '0'..='9' | 'a'..='f' | 'k'..='o' | 'r')
}

pub fn colorize(message: &str) -> Option<Vec<Segment>> {
    if !message.contains('§') && !message.contains('&') && !message.contains('\x1b') {
        return None;
    }

    let mut segments = Vec::new();
    let mut color: Option<u32> = None;
    let mut bold = false;
    let mut pos = 0usize;
    let mut i = 0usize;
    let bytes = message.as_bytes();

    while i < bytes.len() {
        let rest = &message[i..];
        let mut chars = rest.chars();
        let Some(first) = chars.next() else {
            break;
        };

        if first == '§' || first == '&' {
            let after_mark = i + first.len_utf8();
            if let Some(code_raw) = chars.next() {
                let code = code_raw.to_ascii_lowercase();
                let after_code = after_mark + code_raw.len_utf8();
                let next_is_eq = message[after_code..].starts_with('=');
                if is_legacy_code(code) && !next_is_eq {
                    if i > pos {
                        segments.push(Segment {
                            text: message[pos..i].to_owned(),
                            color,
                            bold,
                        });
                    }
                    match code {
                        'r' => {
                            color = None;
                            bold = false;
                        }
                        'l' => {
                            bold = true;
                        }
                        _ => {
                            if let Some(next_color) = legacy_color(code) {
                                color = Some(next_color);
                            }
                        }
                    }
                    pos = after_code;
                    i = after_code;
                    continue;
                }
            }
            i = after_mark;
            continue;
        }

        if first == '\x1b' && message[i + 1..].starts_with('[') {
            let params_start = i + 2;
            let mut j = params_start;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b';') {
                j += 1;
            }
            if j < bytes.len() && matches!(bytes[j], b'm' | b'M') {
                if i > pos {
                    segments.push(Segment {
                        text: message[pos..i].to_owned(),
                        color,
                        bold,
                    });
                }
                let params = &message[params_start..j];
                for part in params.split(';') {
                    let code: u32 = if part.is_empty() {
                        0
                    } else {
                        part.parse().unwrap_or(0)
                    };
                    match code {
                        0 => {
                            color = None;
                            bold = false;
                        }
                        1 => bold = true,
                        22 => bold = false,
                        39 => color = None,
                        30..=37 => {
                            if let Some(c) = legacy_color(ANSI[(code - 30) as usize]) {
                                color = Some(c);
                            }
                        }
                        90..=97 => {
                            if let Some(c) = legacy_color(ANSI_BRIGHT[(code - 90) as usize]) {
                                color = Some(c);
                            }
                        }
                        _ => {}
                    }
                }
                pos = j + 1;
                i = j + 1;
                continue;
            }
        }

        i += first.len_utf8();
    }

    if pos < message.len() {
        segments.push(Segment {
            text: message[pos..].to_owned(),
            color,
            bold,
        });
    }

    Some(segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_returns_none() {
        assert_eq!(colorize("Loaded 42 mods in 1.2s"), None);
    }

    #[test]
    fn parses_legacy_codes_and_ignores_query_params() {
        let segs = colorize("§a§lHello §r&cWorld &a=1").expect("segments");
        assert_eq!(
            segs,
            vec![
                Segment {
                    text: "Hello ".to_owned(),
                    color: Some(0x84bd90ff),
                    bold: true,
                },
                Segment {
                    text: "World &a=1".to_owned(),
                    color: Some(0xe08484ff),
                    bold: false,
                },
            ]
        );
    }

    #[test]
    fn parses_ansi_sgr_sequences() {
        let segs = colorize("\x1b[31;1mERR\x1b[22;39m mid \x1b[92mok\x1b[0m!").expect("segments");
        assert_eq!(
            segs,
            vec![
                Segment {
                    text: "ERR".to_owned(),
                    color: Some(0xc96b6bff),
                    bold: true,
                },
                Segment {
                    text: " mid ".to_owned(),
                    color: None,
                    bold: false,
                },
                Segment {
                    text: "ok".to_owned(),
                    color: Some(0x84bd90ff),
                    bold: false,
                },
                Segment {
                    text: "!".to_owned(),
                    color: None,
                    bold: false,
                },
            ]
        );
    }
}
