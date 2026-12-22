use std::time::Duration;

use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::json;

use crate::error::{Error, Result};

const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

const XERR_NO_PROFILE: u64 = 2_148_916_233;
const XERR_REGION: u64 = 2_148_916_235;
const XERR_ADULT_VERIFICATION: u64 = 2_148_916_236;
const XERR_ADULT_VERIFICATION_KR: u64 = 2_148_916_237;
const XERR_CHILD: u64 = 2_148_916_238;

pub struct Login {
    pub access_token: String,
    pub expires_in: Duration,
    pub profile: Profile,
}

#[derive(Debug, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub skins: Vec<Skin>,
}

#[derive(Debug, Deserialize)]
pub struct Skin {
    pub state: String,
    pub url: String,
    #[serde(default)]
    pub variant: String,
}

impl Profile {
    fn active(&self) -> Option<&Skin> {
        self.skins.iter().find(|skin| skin.state == "ACTIVE")
    }

    pub fn active_skin(&self) -> Option<String> {
        self.active()
            .map(|skin| skin.url.replacen("http://", "https://", 1))
    }

    pub fn has_slim_arms(&self) -> bool {
        self.active().is_some_and(|skin| skin.variant == "SLIM")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxToken {
    token: String,
    display_claims: DisplayClaims,
}

#[derive(Deserialize)]
struct DisplayClaims {
    xui: Vec<UserClaim>,
}

#[derive(Deserialize)]
struct UserClaim {
    uhs: String,
}

#[derive(Deserialize)]
struct XboxFailure {
    #[serde(rename = "XErr")]
    code: u64,
}

#[derive(Deserialize)]
struct MinecraftToken {
    access_token: String,
    expires_in: u64,
}

pub async fn login(http: &Client, microsoft_token: &str) -> Result<Login> {
    let user_token = xbox_user_token(http, microsoft_token).await?;
    let (xsts_token, user_hash) = xsts_token(http, &user_token).await?;
    let token = minecraft_token(http, &user_hash, &xsts_token).await?;
    let profile = profile(http, &token.access_token).await?;
    Ok(Login {
        access_token: token.access_token,
        expires_in: Duration::from_secs(token.expires_in),
        profile,
    })
}

async fn xbox_user_token(http: &Client, microsoft_token: &str) -> Result<String> {
    let body = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={microsoft_token}"),
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT",
    });
    let token: XboxToken = http
        .post(XBL_URL)
        .json(&body)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(token.token)
}

async fn xsts_token(http: &Client, user_token: &str) -> Result<(String, String)> {
    let body = json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [user_token] },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT",
    });
    let response = http.post(XSTS_URL).json(&body).send().await?;
    if response.status() == StatusCode::UNAUTHORIZED {
        let failure: XboxFailure = response.json().await?;
        return Err(xbox_error(failure.code));
    }
    let token: XboxToken = response.error_for_status()?.json().await?;
    let user_hash = token
        .display_claims
        .xui
        .into_iter()
        .next()
        .ok_or(Error::Xbox(0))?
        .uhs;
    Ok((token.token, user_hash))
}

fn xbox_error(code: u64) -> Error {
    match code {
        XERR_NO_PROFILE | XERR_ADULT_VERIFICATION | XERR_ADULT_VERIFICATION_KR => {
            Error::NoXboxProfile
        }
        XERR_REGION => Error::XboxRegionBlocked,
        XERR_CHILD => Error::XboxChildAccount,
        other => Error::Xbox(other),
    }
}

async fn minecraft_token(http: &Client, user_hash: &str, xsts: &str) -> Result<MinecraftToken> {
    let body = json!({ "identityToken": format!("XBL3.0 x={user_hash};{xsts}") });
    let response = http.post(LOGIN_URL).json(&body).send().await?;
    if response.status() == StatusCode::FORBIDDEN {
        return Err(forbidden_error(&response.text().await?));
    }
    Ok(response.error_for_status()?.json().await?)
}

fn forbidden_error(body: &str) -> Error {
    #[cfg(debug_assertions)]
    eprintln!("minecraft login 403: {body}");
    if body.contains("Invalid app registration") {
        Error::AppNotApproved
    } else {
        Error::AuthRejected(format!("403 {body}"))
    }
}

async fn profile(http: &Client, access_token: &str) -> Result<Profile> {
    let response = http
        .get(PROFILE_URL)
        .bearer_auth(access_token)
        .send()
        .await?;
    if response.status() == StatusCode::NOT_FOUND {
        return Err(Error::NotOwned);
    }
    Ok(response.error_for_status()?.json().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_active_skin_url_to_https() {
        let profile: Profile = serde_json::from_str(
            r#"{"id":"a","name":"b","skins":[
                {"state":"INACTIVE","url":"http://textures.minecraft.net/old"},
                {"state":"ACTIVE","url":"http://textures.minecraft.net/new"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(
            profile.active_skin().as_deref(),
            Some("https://textures.minecraft.net/new")
        );
    }

    #[test]
    fn only_a_registration_error_means_the_app_is_not_approved() {
        let body = r#"{"errorMessage":"Invalid app registration, see https://aka.ms/AppRegInfo"}"#;
        assert!(matches!(forbidden_error(body), Error::AppNotApproved));
        assert!(matches!(forbidden_error("blocked"), Error::AuthRejected(_)));
    }
}
