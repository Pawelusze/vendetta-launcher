use std::borrow::Cow;

const TOKEN_HIDDEN: &str = "<token_hidden>";
const IP_HIDDEN: &str = "<ip_hidden>";
const SHORTEST_SECRET: usize = 16;
const LOOPBACK_V6: &str = "::1";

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
            || !part.parse::<u16>().is_ok_and(|octet| octet <= 255)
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
    if !run.contains(['.', ':']) {
        return None;
    }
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
    if !text.contains(['.', ':']) {
        return Cow::Borrowed(text);
    }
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

pub fn scrub(secret: Option<&str>, message: String) -> String {
    let message = match secret.filter(|secret| secret.len() >= SHORTEST_SECRET) {
        Some(secret) if message.contains(secret) => message.replace(secret, TOKEN_HIDDEN),
        _ => message,
    };
    match mask_addresses(&message) {
        Cow::Borrowed(_) => message,
        Cow::Owned(masked) => masked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn scrub_hides_the_session_token_and_addresses() {
        let token = "eyJhbGciOiJIUzI1NiJ9.secret";
        assert_eq!(
            scrub(
                Some(token),
                format!("--accessToken {token} from 83.12.4.200")
            ),
            "--accessToken <token_hidden> from <ip_hidden>"
        );
        assert_eq!(scrub(Some("0"), "level 0".to_owned()), "level 0");
    }
}
