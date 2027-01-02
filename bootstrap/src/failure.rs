//! Shared bootstrap failure vocabulary. Native process exits, diagnostic IDs
//! and canonical status codes occupy separate namespaces.
use crate::model::Diagnostic;
use serde::Serialize;

pub(crate) const DOMAIN: &str = "runtime.byg.dev";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(i32)]
pub enum Failure {
    InvalidInput = 65,
    NotFound = 66,
    AlreadyExists = 67,
    NotAvailable = 68,
    ServiceUnavailable = 69,
    Conflict = 70,
    AlreadyCompleted = 71,
    QuotaExceeded = 72,
    NotAuthorized = 73,
    NotAuthenticated = 74,
}
impl Failure {
    const ALL: [Self; 10] = [
        Self::InvalidInput,
        Self::NotFound,
        Self::AlreadyExists,
        Self::NotAvailable,
        Self::ServiceUnavailable,
        Self::Conflict,
        Self::AlreadyCompleted,
        Self::QuotaExceeded,
        Self::NotAuthorized,
        Self::NotAuthenticated,
    ];
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| format!("{f:?}") == name)
    }
    pub fn from_exit(exit: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|f| *f as i32 == exit)
    }
    pub fn details(self) -> (i32, &'static str, &'static str) {
        match self {
            Self::InvalidInput => (3, "INVALID_INPUT", "Check the supplied input."),
            Self::NotFound => (5, "NOT_FOUND", "Check the resource name."),
            Self::AlreadyExists => (6, "ALREADY_EXISTS", "Choose a different resource name."),
            Self::NotAvailable => (9, "NOT_AVAILABLE", "Check availability before proceeding."),
            Self::ServiceUnavailable => (
                14,
                "SERVICE_UNAVAILABLE",
                "The service is temporarily unavailable.",
            ),
            Self::Conflict => (
                10,
                "CONFLICT",
                "Refresh the current state before retrying the operation.",
            ),
            Self::AlreadyCompleted => (
                9,
                "ALREADY_COMPLETED",
                "The operation has already completed.",
            ),
            Self::QuotaExceeded => (8, "QUOTA_EXCEEDED", "Check the available quota."),
            Self::NotAuthorized => (
                7,
                "NOT_AUTHORIZED",
                "Check the permissions for this operation.",
            ),
            Self::NotAuthenticated => (16, "NOT_AUTHENTICATED", "Authenticate before continuing."),
        }
    }

    pub fn diagnostic(self) -> Diagnostic {
        let (code, reason, message) = self.details();
        let mut diagnostic = Diagnostic::new("BYG3011", format!("{self:?}. {message}"));
        diagnostic.failure = Some(self);
        diagnostic.status = Some(Box::new(serde_json::json!({
            "code":code, "message":message, "details":[{
                "@type":"type.googleapis.com/google.rpc.ErrorInfo",
                "domain":DOMAIN,"reason":reason,"metadata":{}
            }]
        })));
        diagnostic
    }
}
