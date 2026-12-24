//! The store against a directory and against the emulator of Azure Blob Storage from `dev/compose.yaml`.

use std::time::SystemTime;

use aws_lc_rs::hmac;
use base64::{Engine, prelude::BASE64_STANDARD};
use bytes::Bytes;
use futures::{StreamExt, TryStreamExt, stream};
use lighttable_store::{PutError, Store, Written};
use sha2::{Digest, Sha256};

const EMULATOR: &str = "http://127.0.0.1:55451/devstoreaccount1";
/// The emulator's key, published in its documentation.
const KEY: &str =
    "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

/// Lighttable never creates containers, so the client it uses cannot.
async fn create_container(name: &str) {
    let date = httpdate::fmt_http_date(SystemTime::now());
    let version = "2023-11-03";
    let text = format!(
        "PUT\n\n\n\n\n\n\n\n\n\n\n\nx-ms-date:{date}\nx-ms-version:{version}\n\
         /devstoreaccount1/devstoreaccount1/{name}\nrestype:container"
    );
    let key = BASE64_STANDARD.decode(KEY).expect("a key");
    let key = hmac::Key::new(hmac::HMAC_SHA256, &key);
    let signature = BASE64_STANDARD.encode(hmac::sign(&key, text.as_bytes()));
    let response = reqwest::Client::new()
        .put(format!("{EMULATOR}/{name}?restype=container"))
        .header("x-ms-date", date)
        .header("x-ms-version", version)
        .header("content-length", "0")
        .header(
            "authorization",
            format!("SharedKey devstoreaccount1:{signature}"),
        )
        .send()
        .await
        .expect("the emulator of dev/compose.yaml runs");
    assert!(response.status().is_success(), "{}", response.status());
}

fn unique(prefix: &str) -> String {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    format!("{prefix}{}", now.expect("after 1970").as_nanos())
}

fn chunks(content: &Bytes) -> impl futures::Stream<Item = Result<Bytes, std::io::Error>> {
    let chunks: Vec<_> = (0..content.len())
        .step_by(100_000)
        .map(|start| Ok(content.slice(start..content.len().min(start + 100_000))))
        .collect();
    stream::iter(chunks)
}

async fn read(store: &Store, id: &str, range: std::ops::Range<u64>) -> Vec<u8> {
    let parts: Vec<Bytes> = store.read(id, range).try_collect().await.expect("read");
    parts.concat()
}

async fn keeps_files(store: &Store) {
    store.check().await.expect("reachable");
    let large: Bytes = (0..20_000_000_u32).map(|n| (n % 251) as u8).collect();
    let size = large.len() as u64;
    for (id, content) in [
        ("empty", Bytes::new()),
        ("small", Bytes::from_static(b"Hello")),
        ("exact", large.slice(..8 * 1024 * 1024)),
        ("large", large.clone()),
    ] {
        let sha256 = Sha256::digest(&content);
        let expected = Written {
            size: content.len() as u64,
            sha256: sha256.iter().map(|byte| format!("{byte:02x}")).collect(),
        };
        let written = store.put(id, chunks(&content), size).await;
        assert_eq!(written.expect("written"), expected);
        assert!(read(store, id, 0..expected.size).await == content, "{id}");
    }
    let part = read(store, "large", 8_000_000..17_000_001).await;
    assert!(part == large.slice(8_000_000..17_000_001));

    let refused = store.put("too-large", chunks(&large), size - 1).await;
    assert!(matches!(refused, Err(PutError::TooLarge)));
    let broken = chunks(&large).chain(stream::iter([Err(std::io::Error::other("gone"))]));
    let refused = store.put("broken", broken, size).await;
    assert!(matches!(refused, Err(PutError::Interrupted(_))));
    for id in ["too-large", "broken", "never"] {
        let missing = store.read(id, 0..1).try_collect::<Vec<_>>().await;
        assert!(missing.is_err(), "{id}");
    }
    let ids = ["empty", "small", "exact", "large", "never"].map(str::to_owned);
    assert_eq!(store.delete(&ids).await.len(), ids.len());
    assert!(
        store
            .read("small", 0..1)
            .try_collect::<Vec<_>>()
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_directory_keeps_files() {
    let directory = std::env::temp_dir().join(unique("lighttable-store-"));
    let location = format!("file://{}", directory.display());
    let store = Store::open(&location, |_| None).expect("opened");
    keeps_files(&store).await;
    std::fs::remove_dir_all(directory).expect("removed");
}

#[tokio::test]
async fn azure_keeps_files() {
    let container = unique("test");
    create_container(&container).await;
    let store = Store::open(&format!("{EMULATOR}/{container}"), |_| None).expect("opened");
    keeps_files(&store).await;
}

#[test]
fn locations_are_checked() {
    for bad in [
        "",
        "account/container",
        "http://account.blob.core.windows.net/container",
        "https://account.blob.core.windows.net",
        "https://account.blob.core.windows.net/",
        "https://account.blob.core.windows.net/a/b",
        "http://127.0.0.1:55451/other/container",
    ] {
        assert!(Store::open(bad, |_| None).is_err(), "{bad}");
    }
    let azure = "https://account.blob.core.windows.net/container";
    assert!(Store::open(azure, |_| None).is_ok());
    let incomplete = |name: &str| (name == "AZURE_FEDERATED_TOKEN_FILE").then(|| "x".to_owned());
    assert!(Store::open(azure, incomplete).is_err());
}
