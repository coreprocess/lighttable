//! The files themselves: Azure Blob Storage, or a directory of this machine.
//!
//! Objects are written once, under an ID nobody used before, and never changed.

use std::{fmt::Write, ops::Range, path::Path as FilePath, sync::Arc, time::Duration};

use bytes::{Bytes, BytesMut};
use futures::{Stream, StreamExt, TryStreamExt, stream};
use object_store::{
    ClientOptions, ObjectStore, ObjectStoreExt, WriteMultipart, azure::MicrosoftAzureBuilder,
    local::LocalFileSystem, path::Path,
};
use sha2::{Digest, Sha256};

/// Files are written in pieces of this size.
const PIECE_BYTES: usize = 8 * 1024 * 1024;
/// Files are read in smaller ones: every reader has one in memory, however slow it is.
const READ_BYTES: usize = 1024 * 1024;
/// Whoever sends nothing for this long has gone away.
const SILENCE: Duration = Duration::from_secs(60);
/// Pieces of one upload that are on their way at the same time.
const PIECES_AT_ONCE: usize = 4;
/// For one piece, not for a whole file.
const TIMEOUT: Duration = Duration::from_secs(60);
const EMULATOR_ACCOUNT: &str = "devstoreaccount1";
/// Published in the emulator's documentation; it opens nothing but emulators.
const EMULATOR_KEY: &str =
    "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("BLOB_STORE: {0}")]
    Location(String),
    #[error("the store failed: {0}")]
    Store(#[from] object_store::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum PutError {
    /// Larger than allowed.
    #[error("the file is too large")]
    TooLarge,
    /// The one who sent the file went away.
    #[error("the upload was interrupted: {0}")]
    Interrupted(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub size: u64,
    /// SHA-256 in hexadecimal digits.
    pub sha256: String,
}

#[derive(Clone)]
pub struct Store {
    objects: Arc<dyn ObjectStore>,
}

fn key(id: &str) -> Path {
    Path::from(id)
}

impl Store {
    /// `https://<account>.blob.core.windows.net/<container>` or `file:///<directory>`. For Azure `variable` names the
    /// pod's workload identity (`AZURE_*`); without one, the developer's Azure CLI is used.
    pub fn open(
        location: &str,
        variable: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, StoreError> {
        let objects: Arc<dyn ObjectStore> = match location.strip_prefix("file://") {
            Some(directory) => {
                let directory = FilePath::new(directory);
                std::fs::create_dir_all(directory)
                    .map_err(|error| StoreError::Location(error.to_string()))?;
                Arc::new(LocalFileSystem::new_with_prefix(directory)?)
            }
            None => Arc::new(azure(location, variable)?),
        };
        Ok(Self { objects })
    }

    /// Writes an object of at most `max` bytes. What was written of a file that fails is not visible and goes away by
    /// itself.
    pub async fn put<E: std::fmt::Display>(
        &self,
        id: &str,
        body: impl Stream<Item = Result<Bytes, E>>,
        max: u64,
    ) -> Result<Written, PutError> {
        let mut body = std::pin::pin!(body);
        let mut hasher = Sha256::new();
        let mut size = 0;
        let mut piece = BytesMut::new();
        let mut upload: Option<WriteMultipart> = None;
        loop {
            let next = match tokio::time::timeout(SILENCE, body.next()).await {
                Ok(next) => next.transpose().map_err(|error| error.to_string()),
                Err(_) => Err("nothing came any more".to_owned()),
            };
            let next = next.map_err(PutError::Interrupted);
            let bytes = match next {
                Ok(None) => break,
                Ok(Some(bytes)) if size + bytes.len() as u64 <= max => bytes,
                failed => {
                    give_up(upload).await;
                    return Err(failed.err().unwrap_or(PutError::TooLarge));
                }
            };
            size += bytes.len() as u64;
            hasher.update(&bytes);
            piece.extend_from_slice(&bytes);
            if piece.len() < PIECE_BYTES {
                continue;
            }
            let mut parts = match upload.take() {
                Some(parts) => parts,
                None => {
                    let parts = self.objects.put_multipart(&key(id)).await;
                    WriteMultipart::new_with_chunk_size(
                        parts.map_err(StoreError::from)?,
                        PIECE_BYTES,
                    )
                }
            };
            parts.put(piece.split().freeze());
            if let Err(error) = parts.wait_for_capacity(PIECES_AT_ONCE).await {
                give_up(Some(parts)).await;
                return Err(StoreError::from(error).into());
            }
            upload = Some(parts);
        }
        match upload {
            Some(mut parts) => {
                parts.put(piece.freeze());
                parts.finish().await.map_err(StoreError::from)?;
            }
            None => {
                let written = self.objects.put(&key(id), piece.freeze().into()).await;
                written.map_err(StoreError::from)?;
            }
        }
        let sha256 = hasher.finalize();
        Ok(Written {
            size,
            sha256: hex(&sha256),
        })
    }

    /// The bytes of an object, piece by piece, so that a slow reader keeps no connection to the store waiting.
    pub fn read(
        &self,
        id: &str,
        range: Range<u64>,
    ) -> impl Stream<Item = Result<Bytes, StoreError>> + Send + use<> {
        let objects = Arc::clone(&self.objects);
        let key = key(id);
        let end = range.end;
        let pieces = stream::iter((range.start..end).step_by(READ_BYTES));
        pieces
            .map(move |start| {
                let (objects, key) = (Arc::clone(&objects), key.clone());
                async move {
                    objects
                        .get_range(&key, start..end.min(start + READ_BYTES as u64))
                        .await
                }
            })
            .buffered(1)
            .map_err(StoreError::from)
    }

    /// Deletes objects and returns those that are gone now, also when they were not there.
    pub async fn delete(&self, ids: &[String]) -> Vec<String> {
        let deletions = ids.iter().cloned().map(|id| async move {
            match self.objects.delete(&key(&id)).await {
                Ok(()) | Err(object_store::Error::NotFound { .. }) => Some(id),
                Err(error) => {
                    tracing::warn!(object = id, %error, "not deleted; tried again later");
                    None
                }
            }
        });
        let deletions = stream::iter(deletions).buffer_unordered(PIECES_AT_ONCE);
        deletions.filter_map(std::future::ready).collect().await
    }

    /// Fails when the store does not answer or refuses this process.
    pub async fn check(&self) -> Result<(), StoreError> {
        match self.objects.head(&key("check")).await {
            Ok(_) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

async fn give_up(upload: Option<WriteMultipart>) {
    if let Some(upload) = upload
        && let Err(error) = upload.abort().await
    {
        tracing::debug!(%error, "an unfinished upload was not taken back");
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(text, "{byte:02x}").expect("text takes any text");
    }
    text
}

fn azure(
    location: &str,
    variable: impl Fn(&str) -> Option<String>,
) -> Result<object_store::azure::MicrosoftAzure, StoreError> {
    let wrong = || {
        StoreError::Location(
            "https://<account>.blob.core.windows.net/<container> or file:///<directory>".to_owned(),
        )
    };
    let builder = MicrosoftAzureBuilder::new()
        .with_client_options(ClientOptions::new().with_timeout(TIMEOUT));
    // the emulator has the account in the path and a key everybody knows
    if let Some(rest) = location.strip_prefix("http://127.0.0.1:") {
        let mut parts = rest.trim_end_matches('/').splitn(3, '/');
        let (Some(port), Some(EMULATOR_ACCOUNT), Some(container)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(wrong());
        };
        let endpoint = format!("http://127.0.0.1:{port}/{EMULATOR_ACCOUNT}");
        return Ok(builder
            .with_account(EMULATOR_ACCOUNT)
            .with_access_key(EMULATOR_KEY)
            .with_container_name(container)
            .with_endpoint(endpoint)
            .with_client_options(
                ClientOptions::new()
                    .with_timeout(TIMEOUT)
                    .with_allow_http(true),
            )
            .build()?);
    }
    let address = location.strip_prefix("https://").ok_or_else(wrong)?;
    let (host, container) = address.split_once('/').ok_or_else(wrong)?;
    let container = container.trim_end_matches('/');
    let account = host.split('.').next().unwrap_or_default();
    if account.is_empty() || container.is_empty() || container.contains('/') {
        return Err(wrong());
    }
    let mut builder = builder
        .with_account(account)
        .with_container_name(container)
        .with_endpoint(format!("https://{host}"));
    let variable = |name: &str| variable(name).filter(|value| !value.trim().is_empty());
    match variable("AZURE_FEDERATED_TOKEN_FILE") {
        Some(file) => {
            let required = |name: &str| {
                variable(name).ok_or_else(|| {
                    StoreError::Location(format!(
                        "AZURE_FEDERATED_TOKEN_FILE is set, but {name} is not"
                    ))
                })
            };
            builder = builder
                .with_federated_token_file(file)
                .with_client_id(required("AZURE_CLIENT_ID")?)
                .with_tenant_id(required("AZURE_TENANT_ID")?);
            if let Some(authority) = variable("AZURE_AUTHORITY_HOST") {
                builder = builder.with_authority_host(authority);
            }
        }
        None => builder = builder.with_use_azure_cli(true),
    }
    Ok(builder.build()?)
}
