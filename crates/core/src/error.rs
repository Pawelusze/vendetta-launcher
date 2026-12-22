use serde::{Serialize, Serializer};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Network(#[from] reqwest::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("{0}")]
    Keychain(#[from] keyring::Error),
    #[error("{0}")]
    Task(#[from] tokio::task::JoinError),
    #[error("{0}")]
    System(String),
    #[error("{0}")]
    Trash(#[from] trash::Error),
    #[error("{0}")]
    Random(#[from] getrandom::Error),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("checksum mismatch: {0}")]
    Checksum(String),
    #[error("build has no Microsoft client id")]
    AuthNotConfigured,
    #[error("sign-in cancelled")]
    AuthCancelled,
    #[error("sign-in timed out")]
    AuthTimedOut,
    #[error("Microsoft rejected the sign-in: {0}")]
    AuthRejected(String),
    #[error("Azure application is not approved for the Minecraft API")]
    AppNotApproved,
    #[error("refresh token is no longer valid")]
    SessionExpired,
    #[error("Prism Launcher session is no longer valid")]
    PrismSessionExpired,
    #[error("account limit reached")]
    TooManyAccounts,
    #[error("no Xbox profile on this account")]
    NoXboxProfile,
    #[error("Xbox Live is unavailable in this region")]
    XboxRegionBlocked,
    #[error("child account needs a family group")]
    XboxChildAccount,
    #[error("Xbox Live error {0}")]
    Xbox(u64),
    #[error("account does not own the game")]
    NotOwned,
    #[error("no account selected")]
    NotSignedIn,
    #[error("unknown version: {0}")]
    UnknownVersion(String),
    #[error("no Java runtime for {0}")]
    NoJavaRuntime(String),
    #[error("this version needs Rosetta 2")]
    RosettaRequired,
    #[error("a launch is already in progress")]
    Busy,
    #[error("launch cancelled")]
    Cancelled,
    #[error("game exited with code {0}")]
    GameCrashed(i32),
    #[error("{0}")]
    IncompatibleMods(String),
    #[error("pre-launch command failed")]
    HookFailed,
    #[error("unknown instance: {0}")]
    UnknownInstance(String),
    #[error("loader has no build for this game version")]
    LoaderUnavailable,
    #[error("unsupported loader: {0}")]
    UnsupportedLoader(String),
    #[error("loader processor failed: {0}")]
    ProcessorFailed(String),
    #[error("no compatible version of {0}")]
    NoCompatibleVersion(String),
    #[error("unsafe modpack entry: {0}")]
    UnsafePack(String),
    #[error("java executable not found: {0}")]
    InvalidJavaPath(String),
    #[error("invalid profile name")]
    InvalidProfileName,
    #[error("unsupported texture source: {0}")]
    InvalidTextureSource(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Network(_) => "network",
            Self::Archive(_) => "corruptArchive",
            Self::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => "permissionDenied",
            Self::Io(_)
            | Self::Json(_)
            | Self::Task(_)
            | Self::Trash(_)
            | Self::InvalidTextureSource(_) => "storage",
            Self::System(_) | Self::Random(_) => "system",
            Self::InvalidInput(_) => "invalidInput",
            Self::Keychain(_) => "keychain",
            Self::Checksum(_) => "checksum",
            Self::AuthNotConfigured => "authNotConfigured",
            Self::AuthCancelled => "authCancelled",
            Self::AuthTimedOut => "authTimedOut",
            Self::AuthRejected(_) => "authRejected",
            Self::AppNotApproved => "appNotApproved",
            Self::SessionExpired => "sessionExpired",
            Self::PrismSessionExpired => "prismSessionExpired",
            Self::TooManyAccounts => "tooManyAccounts",
            Self::NoXboxProfile => "noXboxProfile",
            Self::XboxRegionBlocked => "xboxRegionBlocked",
            Self::XboxChildAccount => "xboxChildAccount",
            Self::Xbox(_) => "xbox",
            Self::NotOwned => "notOwned",
            Self::NotSignedIn => "notSignedIn",
            Self::UnknownVersion(_) => "unknownVersion",
            Self::NoJavaRuntime(_) => "noJavaRuntime",
            Self::RosettaRequired => "rosettaRequired",
            Self::Busy => "busy",
            Self::Cancelled => "cancelled",
            Self::GameCrashed(_) => "gameCrashed",
            Self::IncompatibleMods(_) => "incompatibleMods",
            Self::HookFailed => "hookFailed",
            Self::UnknownInstance(_) => "unknownInstance",
            Self::LoaderUnavailable => "loaderUnavailable",
            Self::UnsupportedLoader(_) => "unsupportedLoader",
            Self::ProcessorFailed(_) => "processorFailed",
            Self::NoCompatibleVersion(_) => "noCompatibleVersion",
            Self::UnsafePack(_) => "unsafePack",
            Self::InvalidJavaPath(_) => "invalidJavaPath",
            Self::InvalidProfileName => "invalidProfileName",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub detail: String,
}

impl From<&Error> for Failure {
    fn from(error: &Error) -> Self {
        Self {
            code: error.code(),
            detail: error.to_string(),
        }
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        Failure::from(self).serialize(serializer)
    }
}
