use keyring::{Entry, Error as KeyringError};
use tokio::task::spawn_blocking;

use crate::core::error::{Error, Result};

const SERVICE: &str = "dev.cobble.launcher";

pub async fn load(account: &str) -> Result<Option<String>> {
    let account = account.to_owned();
    spawn_blocking(
        move || match Entry::new(SERVICE, &account)?.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(Error::from(error)),
        },
    )
    .await?
}

pub async fn save(account: &str, token: &str) -> Result<()> {
    let (account, token) = (account.to_owned(), token.to_owned());
    spawn_blocking(move || Ok(Entry::new(SERVICE, &account)?.set_password(&token)?)).await?
}

pub async fn delete(account: &str) -> Result<()> {
    let account = account.to_owned();
    spawn_blocking(
        move || match Entry::new(SERVICE, &account)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(Error::from(error)),
        },
    )
    .await?
}
