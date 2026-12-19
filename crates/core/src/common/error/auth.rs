use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("password must be at least {min} characters")]
    PasswordTooShort { min: usize },
    #[error("password is too long")]
    PasswordTooLong,
    #[error("username must be 1 to {max} characters")]
    UsernameLength { max: usize },
    #[error("username contains a control character")]
    UsernameControl,
    #[error("token name must be 1 to {max} characters")]
    TokenNameLength { max: usize },
    #[error("token name contains a control character")]
    TokenNameControl,
    #[error("user {id} not found")]
    UserNotFound { id: String },
    #[error("authentication is disabled")]
    AuthenticationDisabled,
    #[error("the hook endpoint is disabled on a non-loopback address")]
    HookEndpointDisabled,
    #[error("a valid hook token is required")]
    HookTokenRequired,
    #[error("oauth consent request was not found")]
    OAuthConsentNotFound,
    #[error("oauth consent request expired or was not found")]
    OAuthConsentExpired,
    #[error("invalid username or password")]
    InvalidCredentials,
    #[error("sign in required")]
    SignInRequired,
    #[error("an interactive session is required")]
    SessionRequired,
    #[error("current password is incorrect")]
    CurrentPasswordIncorrect,
    #[error("the current session is not active")]
    CurrentSessionInactive,
    #[error("sign in requires https outside loopback")]
    SignInRequiresHttps,
    #[error("cross-origin cookie access is not allowed")]
    CrossOriginCookieAccess,
    #[error("invalid Origin header")]
    InvalidOriginHeader,
    #[error("cross-origin request is not allowed")]
    CrossOriginNotAllowed,
    #[error("too many sign-in attempts")]
    TooManySignInAttempts,
    #[error("cannot demote the last administrator")]
    CannotDemoteLastAdministrator,
    #[error("password was changed concurrently")]
    PasswordChangedConcurrently,
    #[error("user already exists: {username}")]
    UserAlreadyExists { username: String },
    #[error("token name already exists: {name}")]
    TokenNameAlreadyExists { name: String },
    #[error("oauth consent request expired or was already handled")]
    OAuthConsentHandled,
    #[error("cannot build login redirect")]
    CannotBuildLoginRedirect,
    #[error("cannot build consent redirect")]
    CannotBuildConsentRedirect,
    #[error("the request policy is missing")]
    RequestPolicyMissing,
}

impl AppErrorDomain for AuthError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::PasswordTooShort { .. }
            | Self::PasswordTooLong
            | Self::UsernameLength { .. }
            | Self::UsernameControl
            | Self::TokenNameLength { .. }
            | Self::TokenNameControl => AppErrorKind::Validation,
            Self::UserNotFound { .. }
            | Self::AuthenticationDisabled
            | Self::HookEndpointDisabled
            | Self::OAuthConsentNotFound
            | Self::OAuthConsentExpired => AppErrorKind::NotFound,
            Self::SessionRequired
            | Self::SignInRequiresHttps
            | Self::CrossOriginCookieAccess
            | Self::InvalidOriginHeader
            | Self::CrossOriginNotAllowed
            | Self::CurrentPasswordIncorrect => AppErrorKind::Forbidden,
            Self::InvalidCredentials
            | Self::SignInRequired
            | Self::CurrentSessionInactive
            | Self::HookTokenRequired => AppErrorKind::Unauthorized,
            Self::TooManySignInAttempts => AppErrorKind::RateLimited,
            Self::CannotDemoteLastAdministrator
            | Self::PasswordChangedConcurrently
            | Self::UserAlreadyExists { .. }
            | Self::TokenNameAlreadyExists { .. }
            | Self::OAuthConsentHandled => AppErrorKind::Conflict,
            Self::CannotBuildLoginRedirect
            | Self::CannotBuildConsentRedirect
            | Self::RequestPolicyMissing => AppErrorKind::Unexpected,
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
