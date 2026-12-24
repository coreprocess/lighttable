//! Access tokens for Azure: the pod's workload identity, or the developer's Azure CLI.

mod cache;
mod cli;
mod workload;

use std::{sync::Arc, time::SystemTime};

use async_trait::async_trait;

use self::{cache::CachedTokens, cli::AzureCli, workload::WorkloadIdentity};

#[derive(Debug, Clone, thiserror::Error)]
#[error("no Azure access token: {0}")]
pub struct TokenError(pub String);

#[async_trait]
pub trait TokenSource: Send + Sync {
    /// A valid token for the scope, for example `https://graph.microsoft.com/.default`.
    async fn token(&self, scope: &str) -> Result<String, TokenError>;
}

/// A token and the moment it stops working. It has no `Debug`, so that it cannot end up in a log.
#[derive(Clone)]
struct AccessToken {
    secret: String,
    expires_at: SystemTime,
}

/// Where new tokens come from; [`CachedTokens`] decides when one is needed.
#[async_trait]
trait TokenIssuer: Send + Sync + 'static {
    async fn issue(&self, scope: &str) -> Result<AccessToken, TokenError>;
}

/// The token source this process can use: workload identity inside a cluster, otherwise the Azure CLI. The CLI takes
/// tokens from the tenant of `AZURE_SUBSCRIPTION_ID`: the developer's default subscription may belong to another one.
pub fn from_env() -> Result<Arc<dyn TokenSource>, TokenError> {
    from_variables(|name| std::env::var(name).ok())
}

fn from_variables(
    variable: impl Fn(&str) -> Option<String>,
) -> Result<Arc<dyn TokenSource>, TokenError> {
    let variable = |name: &str| variable(name).filter(|value| !value.trim().is_empty());
    let Some(token_file) = variable("AZURE_FEDERATED_TOKEN_FILE") else {
        let cli = AzureCli::new(variable("AZURE_SUBSCRIPTION_ID"));
        return Ok(Arc::new(CachedTokens::new(cli)));
    };
    let required = |name: &str| {
        variable(name).ok_or_else(|| {
            TokenError(format!(
                "AZURE_FEDERATED_TOKEN_FILE is set, but {name} is not"
            ))
        })
    };
    let identity = WorkloadIdentity::new(
        &required("AZURE_TENANT_ID")?,
        required("AZURE_CLIENT_ID")?,
        token_file.into(),
        variable("AZURE_AUTHORITY_HOST").as_deref(),
    )?;
    Ok(Arc::new(CachedTokens::new(identity)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_incomplete_workload_identity_is_an_error() {
        let source = from_variables(|name| {
            (name == "AZURE_FEDERATED_TOKEN_FILE").then(|| "/var/run/token".to_owned())
        });
        let error = source.err().expect("an error");
        assert!(error.0.contains("AZURE_TENANT_ID"), "{error}");
    }
}
