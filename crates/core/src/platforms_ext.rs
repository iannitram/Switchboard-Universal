//! Extended Mac & Windows platform descriptors (Wave 48, `platforms-mac-win-seams`).
//!
//! Supplements `crate::platform` without altering its locked 1.0 stubs and
//! without spawning any subprocesses.

use crate::platform::{Os, Probe};
use crate::CoreError;
use serde::{Deserialize, Deserializer, Serialize};

/// Extended loadout probe catalog for Linux, macOS, and Windows (IT-1).
///
/// On Linux this delegates directly to the locked 1.0 table in `crate::platform`.
/// On macOS and Windows it returns 10 static probe descriptors.
#[must_use]
pub fn extended_loadout_probes(os: Os) -> &'static [Probe] {
    match os {
        Os::Linux => crate::platform::loadout_probes(Os::Linux),
        Os::Mac => &MAC_PROBES,
        Os::Windows => &WINDOWS_PROBES,
    }
}

static MAC_PROBES: [Probe; 10] = [
    Probe {
        name: "claude",
        program: "claude",
        args: &["auth", "status"],
    },
    Probe {
        name: "codex",
        program: "codex",
        args: &["login", "status"],
    },
    Probe {
        name: "gh",
        program: "gh",
        args: &["auth", "status"],
    },
    Probe {
        name: "llama-swap",
        program: "curl",
        args: &["-fsS", "--max-time", "5", "http://127.0.0.1:8082/v1/models"],
    },
    Probe {
        name: "cargo",
        program: "cargo",
        args: &["--version"],
    },
    Probe {
        name: "node",
        program: "node",
        args: &["--version"],
    },
    Probe {
        name: "python3",
        program: "python3",
        args: &["--version"],
    },
    Probe {
        name: "gemini",
        program: "agy",
        args: &["--version"],
    },
    Probe {
        name: "fleet status",
        program: "fleet",
        args: &["status"],
    },
    Probe {
        name: "fleet errors",
        program: "fleet",
        args: &["errors"],
    },
];

static WINDOWS_PROBES: [Probe; 10] = [
    Probe {
        name: "claude",
        program: "claude",
        args: &["auth", "status"],
    },
    Probe {
        name: "codex",
        program: "codex",
        args: &["login", "status"],
    },
    Probe {
        name: "gh",
        program: "gh",
        args: &["auth", "status"],
    },
    Probe {
        name: "llama-swap",
        program: "curl.exe",
        args: &["-fsS", "--max-time", "5", "http://127.0.0.1:8082/v1/models"],
    },
    Probe {
        name: "cargo",
        program: "cargo",
        args: &["--version"],
    },
    Probe {
        name: "node",
        program: "node",
        args: &["--version"],
    },
    Probe {
        name: "python",
        program: "py",
        args: &["-3", "--version"],
    },
    Probe {
        name: "gemini",
        program: "agy",
        args: &["--version"],
    },
    Probe {
        name: "fleet status",
        program: "fleet",
        args: &["status"],
    },
    Probe {
        name: "fleet errors",
        program: "fleet",
        args: &["errors"],
    },
];

/// Desktop packaging format for a target OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleKind {
    AppImage,
    Dmg,
    Nsis,
}

impl BundleKind {
    #[must_use]
    pub const fn default_extension(self) -> &'static str {
        match self {
            Self::AppImage => "AppImage",
            Self::Dmg => "dmg",
            Self::Nsis => "exe",
        }
    }
}

/// Platform packaging descriptor and external CLI binary path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BundleSpec {
    pub kind: BundleKind,
    pub extension: &'static str,
    pub external_cli_relpath: String,
}

impl<'de> Deserialize<'de> for BundleSpec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct RawBundleSpec {
            kind: BundleKind,
            external_cli_relpath: String,
        }

        let raw = RawBundleSpec::deserialize(deserializer)?;
        Ok(Self {
            extension: raw.kind.default_extension(),
            kind: raw.kind,
            external_cli_relpath: raw.external_cli_relpath,
        })
    }
}

/// Returns the packaging specification for `os` and a validated Rust `target_triple`.
pub fn bundle_spec_for(os: Os, target_triple: &str) -> Result<BundleSpec, CoreError> {
    if target_triple.is_empty() || target_triple.trim() != target_triple {
        return Err(CoreError::Refused(
            "target triple must be non-empty with no leading or trailing whitespace".into(),
        ));
    }
    if target_triple.starts_with('-')
        || target_triple.ends_with('.')
        || target_triple.contains("..")
        || !target_triple
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(CoreError::Refused(format!(
            "target triple `{target_triple}` contains disallowed characters"
        )));
    }

    let (kind, external_cli_relpath) = match os {
        Os::Linux => (
            BundleKind::AppImage,
            format!("binaries/switchboard-{target_triple}"),
        ),
        Os::Mac => (
            BundleKind::Dmg,
            format!("binaries/switchboard-{target_triple}"),
        ),
        Os::Windows => (
            BundleKind::Nsis,
            format!("binaries/switchboard-{target_triple}.exe"),
        ),
    };

    Ok(BundleSpec {
        kind,
        extension: kind.default_extension(),
        external_cli_relpath,
    })
}

/// Descriptor for a keychain command without executing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeychainCommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub stores_credential: bool,
}

fn validate_keychain_field(label: &str, value: &str) -> Result<(), CoreError> {
    if value.is_empty() || value.trim() != value {
        return Err(CoreError::Refused(format!(
            "keychain {label} must be non-empty with no leading or trailing whitespace"
        )));
    }
    if value.starts_with('-') || value.starts_with('/') {
        return Err(CoreError::Refused(format!(
            "keychain {label} must not start with `-` or `/` (flag injection guard)"
        )));
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'@'))
    {
        return Err(CoreError::Refused(format!(
            "keychain {label} contains disallowed characters"
        )));
    }
    Ok(())
}

/// Builds a read-only OS keychain command descriptor without invoking it.
pub fn keychain_read_spec(
    os: Os,
    service: &str,
    account: &str,
) -> Result<KeychainCommandSpec, CoreError> {
    validate_keychain_field("service", service)?;
    validate_keychain_field("account", account)?;

    match os {
        Os::Mac => Ok(KeychainCommandSpec {
            program: "security".into(),
            args: vec![
                "find-generic-password".into(),
                "-s".into(),
                service.into(),
                "-a".into(),
                account.into(),
                "-w".into(),
            ],
            stores_credential: false,
        }),
        Os::Windows => Ok(KeychainCommandSpec {
            program: "powershell.exe".into(),
            args: vec![
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                "Get-StoredCredential".into(),
                "-Target".into(),
                service.into(),
            ],
            stores_credential: false,
        }),
        Os::Linux => {
            if service != "github" {
                return Err(CoreError::Refused(format!(
                    "Linux 1.0 uses `gh auth token` for service `github`; `{service}` is refused until keyring approval"
                )));
            }
            Ok(KeychainCommandSpec {
                program: "gh".into(),
                args: vec!["auth".into(), "token".into()],
                stores_credential: false,
            })
        }
    }
}

/// Builds a credential-storing OS keychain command descriptor.
///
/// Enforces `R34`/`U7`: storing a credential is always refused unless `owner_approved` is `true`.
pub fn keychain_store_spec(
    os: Os,
    service: &str,
    account: &str,
    owner_approved: bool,
) -> Result<KeychainCommandSpec, CoreError> {
    if !owner_approved {
        return Err(CoreError::Refused(
            "storing a credential requires explicit owner approval (R34)".into(),
        ));
    }
    validate_keychain_field("service", service)?;
    validate_keychain_field("account", account)?;

    let (program, args) = match os {
        Os::Mac => (
            "security".into(),
            vec![
                "add-generic-password".into(),
                "-U".into(),
                "-s".into(),
                service.into(),
                "-a".into(),
                account.into(),
                "-w".into(),
            ],
        ),
        Os::Windows => (
            "cmdkey".into(),
            vec![format!("/generic:{service}"), format!("/user:{account}")],
        ),
        Os::Linux => (
            "secret-tool".into(),
            vec![
                "store".into(),
                "--label=switchboard".into(),
                "service".into(),
                service.into(),
                "account".into(),
                account.into(),
            ],
        ),
    };

    Ok(KeychainCommandSpec {
        program,
        args,
        stores_credential: true,
    })
}
