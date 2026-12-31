use std::collections::BTreeSet;

use switchboard_core::github::webhooks::{
    backfill_due, hex_encode, hmac_sha256, sha256, shared_snapshot_tree_edit,
    verify_github_signature, WebhookAction, WebhookReceiver,
};
use switchboard_core::github::RepoSnapshot;
use switchboard_core::unit::lease::TreeEdit;
use switchboard_core::CoreError;

#[test]
fn sha256_matches_fips_180_4_vectors() {
    assert_eq!(
        hex_encode(&sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex_encode(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn hmac_sha256_matches_rfc_4231_vectors() {
    let key1 = [0x0bu8; 20];
    let msg1 = b"Hi There";
    assert_eq!(
        hex_encode(&hmac_sha256(&key1, msg1)),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );

    let key2 = b"Jefe";
    let msg2 = b"what do ya want for nothing?";
    assert_eq!(
        hex_encode(&hmac_sha256(key2, msg2)),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}

#[test]
fn verify_github_signature_accepts_valid_and_rejects_tampered() {
    let secret = b"test-webhook-secret";
    let body = br#"{"repository":{"full_name":"org/repo"}}"#;
    let sig = format!("sha256={}", hex_encode(&hmac_sha256(secret, body)));

    assert!(verify_github_signature(secret, body, &sig).is_ok());

    let tampered = br#"{"repository":{"full_name":"org/evil"}}"#;
    assert!(matches!(
        verify_github_signature(secret, tampered, &sig),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        verify_github_signature(secret, body, "sha1=deadbeef"),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        verify_github_signature(b"", body, &sig),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn webhook_receiver_checks_path_deduplicates_and_filters_repos() {
    let secret = b"funnel-secret".to_vec();
    let mut watched = BTreeSet::new();
    watched.insert("org/watched".to_string());

    let mut receiver = WebhookReceiver::new("/hooks/abc123", secret.clone(), Some(watched), 8);

    let err = receiver
        .receive(
            "/hooks/wrong",
            "pull_request",
            "deliv-0",
            "sha256=invalid",
            b"not-json",
        )
        .expect_err("wrong path must be refused");
    assert!(matches!(err, CoreError::Refused(_)));

    let pr_body = br#"{"repository":{"full_name":"org/watched"}}"#;
    let pr_sig = format!("sha256={}", hex_encode(&hmac_sha256(&secret, pr_body)));
    let action = receiver
        .receive("/hooks/abc123", "pull_request", "deliv-1", &pr_sig, pr_body)
        .expect("valid watched PR event");
    assert_eq!(
        action,
        WebhookAction::RefreshRepo {
            repo: "org/watched".to_string(),
            event: "pull_request".to_string(),
            delivery_id: "deliv-1".to_string(),
        }
    );

    let dup = receiver
        .receive("/hooks/abc123", "pull_request", "deliv-1", &pr_sig, pr_body)
        .expect("duplicate delivery should return Ignored");
    assert_eq!(
        dup,
        WebhookAction::Ignored {
            event: "pull_request".to_string(),
            reason: "duplicate delivery".to_string(),
        }
    );

    let unwatched_body = br#"{"repository":{"full_name":"org/other"}}"#;
    let unwatched_sig = format!(
        "sha256={}",
        hex_encode(&hmac_sha256(&secret, unwatched_body))
    );
    let unwatched = receiver
        .receive(
            "/hooks/abc123",
            "issues",
            "deliv-2",
            &unwatched_sig,
            unwatched_body,
        )
        .expect("unwatched repo should return Ignored");
    assert_eq!(
        unwatched,
        WebhookAction::Ignored {
            event: "issues".to_string(),
            reason: "repository not watched".to_string(),
        }
    );

    let ping_body = br#"{"zen":"Keep it logically awesome."}"#;
    let ping_sig = format!("sha256={}", hex_encode(&hmac_sha256(&secret, ping_body)));
    let ping = receiver
        .receive("/hooks/abc123", "ping", "deliv-3", &ping_sig, ping_body)
        .expect("ping event should succeed");
    assert_eq!(
        ping,
        WebhookAction::Ping {
            zen: "Keep it logically awesome.".to_string(),
        }
    );
}

#[test]
fn backfill_due_runs_on_startup_and_after_nightly_utc_boundary() {
    assert!(backfill_due(None, 1_700_000_000, 3));

    let day0_02 = 2 * 3_600;
    assert!(!backfill_due(Some(day0_02), day0_02 + 3_599, 3));
    assert!(backfill_due(Some(day0_02), day0_02 + 3_600, 3));

    let day0_03 = 3 * 3_600;
    assert!(!backfill_due(Some(day0_03), day0_03 + 86_399, 3));
    assert!(backfill_due(Some(day0_03), day0_03 + 86_400, 3));
}

#[test]
fn shared_snapshot_tree_edit_validates_repo_and_serializes() {
    let mut snap = RepoSnapshot {
        repo: "org/example".to_string(),
        read_at: 1_700_000_000,
        ..RepoSnapshot::default()
    };

    let edit = shared_snapshot_tree_edit(&snap).expect("valid snapshot");
    match edit {
        TreeEdit::Upsert { path, content } => {
            assert_eq!(path, "snapshots/org/example.json");
            let roundtrip: RepoSnapshot =
                serde_json::from_slice(&content).expect("content must be valid RepoSnapshot JSON");
            assert_eq!(roundtrip.repo, "org/example");
        }
        other => panic!("expected Upsert, got {other:?}"),
    }

    for bad in ["../escape", "./foo", "owner/.", "owner/na me"] {
        snap.repo = bad.to_string();
        assert!(
            matches!(shared_snapshot_tree_edit(&snap), Err(CoreError::Refused(_))),
            "expected Refused for {bad}"
        );
    }
}
