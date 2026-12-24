//! What programs rely on: the description of the API that clients are generated from, and the pod's health.

use crate::common::Server;

#[test]
fn the_checked_in_description_is_current() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../spec/openapi.json");
    let checked_in = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        checked_in == lighttable_server::openapi_json(),
        "in rs/, run: cargo run -p lighttable-server -- openapi > ../spec/openapi.json"
    );
}

#[tokio::test]
async fn a_cluster_learns_whether_the_pod_works() {
    let server = Server::new().await;
    for path in ["/healthz", "/readyz"] {
        let answer = server.fetch(path, &[]).await;
        assert_eq!(
            (answer.status.as_u16(), answer.bytes),
            (200, b"ok".to_vec())
        );
    }
}
