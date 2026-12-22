use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use url::Url;

use crate::core::error::{Error, Result};

const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const SCOPE: &str = "XboxLive.signin offline_access";
const SIGN_IN_WINDOW: Duration = Duration::from_secs(300);
const CLIENT_READ_WINDOW: Duration = Duration::from_secs(5);
const COMPLETED_PAGE: &str = include_str!("completed.html");

#[derive(Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Deserialize)]
struct TokenError {
    error: String,
    #[serde(default)]
    error_description: String,
}

struct Pkce {
    verifier: String,
    challenge: String,
}

impl Pkce {
    fn generate() -> Result<Self> {
        let verifier = random_token()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Ok(Self {
            verifier,
            challenge,
        })
    }
}

enum Callback {
    Code(String),
    Denied(String),
    Ignored,
}

pub async fn authorize(
    http: &Client,
    client_id: &str,
    open_browser: impl FnOnce(&str) -> Result<()>,
) -> Result<Tokens> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let redirect_uri = format!("http://localhost:{}", listener.local_addr()?.port());
    let pkce = Pkce::generate()?;
    let state = random_token()?;

    let url = Url::parse_with_params(
        AUTHORIZE_URL,
        [
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", &redirect_uri),
            ("response_mode", "query"),
            ("scope", SCOPE),
            ("state", &state),
            ("code_challenge", &pkce.challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ],
    )
    .map_err(|error| std::io::Error::other(error.to_string()))?;
    open_browser(url.as_str())?;

    let code = timeout(SIGN_IN_WINDOW, await_code(&listener, &state))
        .await
        .map_err(|_| Error::AuthTimedOut)??;

    exchange(
        http,
        &[
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("scope", SCOPE),
            ("code", &code),
            ("redirect_uri", &redirect_uri),
            ("code_verifier", &pkce.verifier),
        ],
    )
    .await
}

pub async fn refresh(http: &Client, client_id: &str, refresh_token: &str) -> Result<Tokens> {
    let result = exchange(
        http,
        &[
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("scope", SCOPE),
            ("refresh_token", refresh_token),
        ],
    )
    .await;
    match result {
        Err(Error::AuthRejected(reason)) if reason.starts_with("invalid_grant") => {
            Err(Error::SessionExpired)
        }
        other => other,
    }
}

async fn exchange(http: &Client, form: &[(&str, &str)]) -> Result<Tokens> {
    let response = http.post(TOKEN_URL).form(form).send().await?;
    if response.status().is_success() {
        return Ok(response.json().await?);
    }
    let failure: TokenError = response.json().await?;
    Err(Error::AuthRejected(format!(
        "{}: {}",
        failure.error, failure.error_description
    )))
}

async fn await_code(listener: &TcpListener, expected_state: &str) -> Result<String> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let Ok(Ok(request)) = timeout(CLIENT_READ_WINDOW, read_head(&mut stream)).await else {
            continue;
        };
        let callback = parse_callback(&request, expected_state);
        let page = match callback {
            Callback::Ignored => None,
            _ => Some(COMPLETED_PAGE),
        };
        respond(&mut stream, page).await?;
        match callback {
            Callback::Code(code) => return Ok(code),
            Callback::Denied(reason) => return Err(denial(reason)),
            Callback::Ignored => {}
        }
    }
}

fn denial(reason: String) -> Error {
    if reason == "access_denied" {
        Error::AuthCancelled
    } else {
        Error::AuthRejected(reason)
    }
}

async fn read_head(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut buffer = vec![0; 8192];
    let mut filled = 0;
    while filled < buffer.len() {
        let read = stream.read(&mut buffer[filled..]).await?;
        if read == 0 {
            break;
        }
        filled += read;
        if buffer[..filled]
            .windows(4)
            .any(|window| window == b"\r\n\r\n")
        {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&buffer[..filled]).into_owned())
}

fn parse_callback(request: &str, expected_state: &str) -> Callback {
    let Some(target) = request
        .strip_prefix("GET ")
        .and_then(|rest| rest.split_whitespace().next())
    else {
        return Callback::Ignored;
    };
    let Ok(url) = Url::parse(&format!("http://localhost{target}")) else {
        return Callback::Ignored;
    };
    let param = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if param("state").as_deref() != Some(expected_state) {
        return Callback::Ignored;
    }
    match (param("code"), param("error")) {
        (Some(code), _) => Callback::Code(code),
        (None, Some(error)) => Callback::Denied(error),
        (None, None) => Callback::Ignored,
    }
}

async fn respond(stream: &mut TcpStream, page: Option<&str>) -> std::io::Result<()> {
    let (status, body) = match page {
        Some(body) => ("200 OK", body),
        None => ("404 Not Found", ""),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.shutdown().await
}

fn random_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(query: &str) -> String {
        format!("GET /?{query} HTTP/1.1\r\nHost: localhost\r\n\r\n")
    }

    #[test]
    fn accepts_code_with_matching_state() {
        assert!(matches!(
            parse_callback(&request("code=abc&state=s1"), "s1"),
            Callback::Code(code) if code == "abc"
        ));
    }

    #[test]
    fn ignores_code_with_foreign_state() {
        assert!(matches!(
            parse_callback(&request("code=abc&state=other"), "s1"),
            Callback::Ignored
        ));
    }

    #[test]
    fn ignores_unrelated_requests() {
        let favicon = "GET /favicon.ico HTTP/1.1\r\n\r\n";
        assert!(matches!(parse_callback(favicon, "s1"), Callback::Ignored));
    }

    #[test]
    fn reports_denied_consent() {
        assert!(matches!(
            parse_callback(&request("error=access_denied&state=s1"), "s1"),
            Callback::Denied(reason) if reason == "access_denied"
        ));
    }

    #[test]
    fn challenge_matches_rfc7636_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }
}
