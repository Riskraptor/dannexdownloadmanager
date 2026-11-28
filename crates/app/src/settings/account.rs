//! Options → Accounts: a debrid service account (#44) as the settings keep it, its secret
//! sealed on disk.

use super::*;

/// A debrid service account (#44), as Options → Accounts keeps it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DebridAccount {
    /// Stable, for the order and for errors that name the account.
    pub id: u64,
    pub service: mdm_debrid::ServiceKind,
    pub enabled: bool,
    /// The account's name at the service, and its state as last read ("premium, 143 days").
    pub user: String,
    pub state: String,
    /// The credential's JSON (`mdm_debrid::Credential`); on disk its keychain reference, or sealed
    /// (`sealed`, secrets.rs). Never shown, logged or sent anywhere but the service.
    #[serde(with = "sealed")]
    pub secret: String,
}

impl Default for DebridAccount {
    fn default() -> Self {
        DebridAccount {
            id: 0,
            service: Default::default(),
            enabled: true,
            user: String::new(),
            state: String::new(),
            secret: String::new(),
        }
    }
}

/// Never the secret, even in a debug dump.
impl std::fmt::Debug for DebridAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DebridAccount")
            .field("id", &self.id)
            .field("service", &self.service)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl DebridAccount {
    /// For `mdm_debrid`: None when its secret can't be read (signed out, or sealed for another
    /// Windows account).
    pub fn account(&self) -> Option<mdm_debrid::Account> {
        let credential = serde_json::from_str(&self.secret).ok()?;
        Some(mdm_debrid::Account {
            id: self.id,
            service: self.service,
            credential,
        })
    }
}
