//! The configuration of one pod, from environment variables.

use std::{net::SocketAddr, path::PathBuf};

use lighttable_core::terms::Limits;
use url::{Host, Url};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ConfigError(String);

const DEFAULT_FILE_MB: u32 = 500;
const DEFAULT_ARTIFACT_MB: u32 = 2_000;
const DEFAULT_FILES: u32 = 5_000;
const MB: u64 = 1_000_000;

type Result<T> = std::result::Result<T, ConfigError>;

fn error(text: impl Into<String>) -> ConfigError {
    ConfigError(text.into())
}

/// The version of the image; a build on a developer's machine has none.
pub fn version() -> String {
    std::env::var("LIGHTTABLE_VERSION").unwrap_or_else(|_| "dev".to_owned())
}

/// How people sign in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    /// Microsoft Entra ID: one app registration serves the web app and the API.
    Entra {
        tenant_id: String,
        client_id: String,
    },
    /// Nobody signs in, everyone says who they are: only for a server that listens on this machine alone. The file
    /// holds the people and groups; without one there is a single person.
    Open { directory_file: Option<PathBuf> },
}

/// It has no `Debug`, so that its secrets cannot end up in a log.
#[derive(Clone)]
pub struct Config {
    pub listen: SocketAddr,
    /// Where people and programs reach this installation.
    pub public_url: Url,
    pub database_url: String,
    pub master_key: String,
    /// Where the files are.
    pub blob_store: String,
    pub sign_in: SignIn,
    /// The token the cluster gives the pod. The app registration trusts it in place of a secret when people sign in
    /// for an MCP client.
    pub federated_token_file: Option<PathBuf>,
    pub limits: Limits,
    /// The built web app; without it only the API is served.
    pub web_dir: Option<PathBuf>,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let get = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let required = |name: &str| get(name).ok_or_else(|| error(format!("{name} is required")));
        let listen: SocketAddr = get("LISTEN")
            .as_deref()
            .unwrap_or("127.0.0.1:8080")
            .parse()
            .map_err(|_| error("LISTEN: an address and a port, such as 0.0.0.0:8080"))?;
        let public_url = web_address("PUBLIC_URL", &required("PUBLIC_URL")?)?;
        if public_url.path() != "/"
            || public_url.query().is_some()
            || public_url.fragment().is_some()
        {
            return Err(error("PUBLIC_URL: a host of its own, without a path"));
        }
        let sign_in = match (get("ENTRA_CLIENT_ID"), get("SIGN_IN").as_deref()) {
            (Some(client_id), None) => SignIn::Entra {
                tenant_id: required("ENTRA_TENANT_ID")?,
                client_id,
            },
            (None, Some("open")) if listen.ip().is_loopback() => SignIn::Open {
                directory_file: get("DIRECTORY_FILE").map(PathBuf::from),
            },
            (None, Some("open")) => {
                return Err(error(
                    "SIGN_IN=open is for development: LISTEN must be an address of this machine alone",
                ));
            }
            _ => {
                return Err(error(
                    "set ENTRA_TENANT_ID and ENTRA_CLIENT_ID, or SIGN_IN=open for development",
                ));
            }
        };
        let limits = Limits {
            file_bytes: megabytes(&get, "MAX_FILE_MB", DEFAULT_FILE_MB)?,
            artifact_bytes: megabytes(&get, "MAX_ARTIFACT_MB", DEFAULT_ARTIFACT_MB)?,
            files: number(&get, "MAX_FILES")?.unwrap_or(DEFAULT_FILES),
        };
        Ok(Self {
            listen,
            public_url,
            database_url: required("DATABASE_URL")?,
            master_key: required("MASTER_KEY")?,
            blob_store: required("BLOB_STORE")?,
            sign_in,
            federated_token_file: get("AZURE_FEDERATED_TOKEN_FILE").map(PathBuf::from),
            limits,
            web_dir: get("WEB_DIR").map(PathBuf::from),
        })
    }

    pub const fn is_open(&self) -> bool {
        matches!(self.sign_in, SignIn::Open { .. })
    }

    /// The installation as other programs name it: without a path and a trailing slash.
    pub fn origin(&self) -> String {
        self.public_url.origin().ascii_serialization()
    }

    /// An address of this installation.
    pub fn address(&self, path: &str) -> Url {
        self.public_url
            .join(path)
            .expect("a path joins any web address")
    }

    /// Where people open an artifact, and what agents are given.
    pub fn artifact_address(&self, id: &str) -> String {
        self.address(&format!("/a/{id}")).into()
    }
}

/// Plain HTTP only where it cannot be overheard: on this machine.
fn web_address(name: &str, value: &str) -> Result<Url> {
    let url = Url::parse(value).map_err(|cause| error(format!("{name}: {cause}")))?;
    let is_loopback = match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => return Err(error(format!("{name}: an address with a host"))),
    };
    match url.scheme() {
        "https" => Ok(url),
        "http" if is_loopback => Ok(url),
        _ => Err(error(format!("{name}: it must start with https://"))),
    }
}

fn megabytes(get: &impl Fn(&str) -> Option<String>, name: &str, default: u32) -> Result<u64> {
    Ok(u64::from(number(get, name)?.unwrap_or(default)) * MB)
}

fn number(get: &impl Fn(&str) -> Option<String>, name: &str) -> Result<Option<u32>> {
    get(name)
        .map(|value| {
            value
                .parse()
                .ok()
                .filter(|number| *number > 0)
                .ok_or_else(|| error(format!("{name}: a whole number above 0")))
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(variables: &[(&str, &str)]) -> Result<Config> {
        let base = [
            ("PUBLIC_URL", "https://lighttable.example.com"),
            ("DATABASE_URL", "postgres://localhost/lighttable"),
            ("MASTER_KEY", "key"),
            ("BLOB_STORE", "https://account.blob.core.windows.net/files"),
            ("LISTEN", "0.0.0.0:8080"),
        ];
        Config::from_lookup(|name| {
            base.iter()
                .chain(variables)
                .rev()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    const ENTRA: [(&str, &str); 2] = [("ENTRA_TENANT_ID", "tenant"), ("ENTRA_CLIENT_ID", "app")];

    #[test]
    fn nobody_may_forget_the_sign_in() {
        assert!(load(&ENTRA).is_ok());
        assert!(load(&[]).is_err());
        assert!(load(&[ENTRA[1]]).is_err());
        let open = ("SIGN_IN", "open");
        let local = ("LISTEN", "127.0.0.1:8080");
        assert!(load(&[open]).is_err(), "not on a public address");
        assert!(load(&[open, local]).expect("valid").is_open());
        assert!(load(&[ENTRA[0], ENTRA[1], open, local]).is_err());
    }

    #[test]
    fn limits_have_defaults() {
        let limits = load(&ENTRA).expect("valid").limits;
        assert_eq!(limits.file_bytes, 500_000_000);
        let smaller = load(&[ENTRA[0], ENTRA[1], ("MAX_FILE_MB", "30")]);
        assert_eq!(smaller.expect("valid").limits.file_bytes, 30_000_000);
        assert!(load(&[ENTRA[0], ENTRA[1], ("MAX_FILES", "0")]).is_err());
    }

    #[test]
    fn addresses_outside_this_machine_are_encrypted() {
        for bad in [
            "http://lighttable.example.com",
            "lighttable.example.com",
            "ftp://x",
        ] {
            let variables = [ENTRA[0], ENTRA[1], ("PUBLIC_URL", bad)];
            assert!(load(&variables).is_err(), "{bad}");
        }
        let address = load(&ENTRA).expect("valid").artifact_address("art_1");
        assert_eq!(address, "https://lighttable.example.com/a/art_1");
    }
}
