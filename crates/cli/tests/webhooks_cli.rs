use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use switchboard_core::github::webhooks::{hex_encode, hmac_sha256};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn write_json(path: &PathBuf, value: &Value) {
    fs::write(path, serde_json::to_string_pretty(value).unwrap()).unwrap();
}

fn empty_snapshot(repo: &str, read_at: i64) -> Value {
    json!({
        "repo": repo,
        "read_at": read_at,
        "archived": false,
        "issues": [],
        "pulls": [],
        "milestones": [],
        "labels": [],
        "roadmap_md": "",
        "code_map_md": "",
        "partial": []
    })
}

#[test]
fn webhooks_verify_accepts_valid_hmac_signature() {
    let dir = temp_dir("sw-wh-verify-ok");
    let secret_path = dir.join("secret.txt");
    let payload_path = dir.join("payload.json");
    let secret = b"super-secret-token";
    let payload = br#"{"repository":{"full_name":"org/alpha"},"zen":"keep it simple"}"#;
    fs::write(&secret_path, b"super-secret-token\n").unwrap();
    fs::write(&payload_path, payload).unwrap();

    let sig = format!("sha256={}", hex_encode(&hmac_sha256(secret, payload)));
    let out = bin()
        .args([
            "webhooks",
            "verify",
            "--secret-file",
            secret_path.to_str().unwrap(),
            "--signature",
            &sig,
            "--payload",
            payload_path.to_str().unwrap(),
            "--funnel-path",
            "/webhooks/github",
            "--event",
            "ping",
            "--json",
        ])
        .output()
        .expect("run webhooks verify ok");

    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse verify json");
    assert_eq!(v["ok"], true);
    assert_eq!(v["valid"], true);
    assert_eq!(v["event"], "ping");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn webhooks_verify_rejects_forged_signature_with_exit_1() {
    let dir = temp_dir("sw-wh-verify-bad");
    let secret_path = dir.join("secret.txt");
    let payload_path = dir.join("payload.json");
    fs::write(&secret_path, b"real-secret").unwrap();
    fs::write(
        &payload_path,
        br#"{"repository":{"full_name":"org/alpha"}}"#,
    )
    .unwrap();

    let forged = format!("sha256={}", "0".repeat(64));
    let out = bin()
        .args([
            "webhooks",
            "verify",
            "--secret-file",
            secret_path.to_str().unwrap(),
            "--signature",
            &forged,
            "--payload",
            payload_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run webhooks verify forged");

    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stderr).expect("parse error json");
    assert_eq!(v["error"]["code"], "refused");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn webhooks_apply_dry_updates_issue_without_mutating_file() {
    let dir = temp_dir("sw-wh-apply-ok");
    let snap_path = dir.join("snapshot.json");
    let payload_path = dir.join("issue.json");

    let original = empty_snapshot("org/alpha", 100);
    write_json(&snap_path, &original);
    let before_bytes = fs::read(&snap_path).unwrap();

    let payload = json!({
        "action": "opened",
        "repository": { "full_name": "org/alpha" },
        "issue": {
            "number": 7,
            "title": "Add webhook CLI",
            "state": "open",
            "labels": [{ "name": "size:easy" }],
            "body": "Wire verify, apply-dry, backfill-plan."
        }
    });
    write_json(&payload_path, &payload);

    let out = bin()
        .args([
            "webhooks",
            "apply-dry",
            "--snapshot",
            snap_path.to_str().unwrap(),
            "--event",
            "issues",
            "--payload",
            payload_path.to_str().unwrap(),
            "--now",
            "200",
            "--json",
        ])
        .output()
        .expect("run webhooks apply-dry");

    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse apply-dry json");
    assert_eq!(v["changed"], true);
    assert_eq!(v["event"], "issues");
    assert_eq!(v["tree_edit_path"], "snapshots/org/alpha.json");
    assert_eq!(v["snapshot"]["issues"][0]["number"], 7);
    assert_eq!(fs::read(&snap_path).unwrap(), before_bytes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn webhooks_apply_dry_refuses_cross_repo_mismatch_with_exit_1() {
    let dir = temp_dir("sw-wh-apply-mismatch");
    let snap_path = dir.join("snapshot.json");
    let payload_path = dir.join("issue.json");

    write_json(&snap_path, &empty_snapshot("org/alpha", 100));
    write_json(
        &payload_path,
        &json!({
            "repository": { "full_name": "org/beta" },
            "issue": { "number": 1, "title": "Wrong repo", "state": "open" }
        }),
    );

    let out = bin()
        .args([
            "webhooks",
            "apply-dry",
            "--snapshot",
            snap_path.to_str().unwrap(),
            "--event",
            "issues",
            "--payload",
            payload_path.to_str().unwrap(),
            "--now",
            "200",
            "--json",
        ])
        .output()
        .expect("run webhooks apply-dry mismatch");

    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stderr).expect("parse mismatch error json");
    assert_eq!(v["error"]["code"], "refused");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn webhooks_backfill_plan_heals_drifted_repo() {
    let dir = temp_dir("sw-wh-backfill-heal");
    let wh_path = dir.join("webhooks.json");
    let polled_path = dir.join("polled.json");

    let wh = json!([empty_snapshot("org/alpha", 100)]);
    let mut polled_snap = empty_snapshot("org/alpha", 200);
    polled_snap["issues"] = json!([
        {
            "number": 3,
            "title": "Missed issue",
            "state": "open",
            "labels": [],
            "milestone": null,
            "body": "",
            "closed_by_pr": null
        }
    ]);
    let polled = json!([polled_snap]);

    write_json(&wh_path, &wh);
    write_json(&polled_path, &polled);

    let out = bin()
        .args([
            "webhooks",
            "backfill-plan",
            "--webhooks",
            wh_path.to_str().unwrap(),
            "--polled",
            polled_path.to_str().unwrap(),
            "--now",
            "300",
            "--nightly-hour",
            "3",
            "--json",
        ])
        .output()
        .expect("run webhooks backfill-plan heal");

    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse backfill json");
    assert_eq!(v["ran"], true);
    assert_eq!(v["tree_edit_count"], 1);
    assert_eq!(v["repos"][0]["repo"], "org/alpha");
    assert_eq!(v["repos"][0]["status"], "healed");
    assert_eq!(v["repos"][0]["drift"]["issues_drifted"], true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn webhooks_backfill_plan_reports_in_sync_noop() {
    let dir = temp_dir("sw-wh-backfill-sync");
    let wh_path = dir.join("webhooks.json");
    let polled_path = dir.join("polled.json");

    let snap = empty_snapshot("org/alpha", 200);
    write_json(&wh_path, &json!([snap]));
    write_json(&polled_path, &json!([snap]));

    let out = bin()
        .args([
            "webhooks",
            "backfill-plan",
            "--webhooks",
            wh_path.to_str().unwrap(),
            "--polled",
            polled_path.to_str().unwrap(),
            "--now",
            "100000",
            "--last-backfill",
            "1000",
            "--nightly-hour=3",
            "--json",
        ])
        .output()
        .expect("run webhooks backfill-plan sync");

    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse backfill sync json");
    assert_eq!(v["ran"], true);
    assert_eq!(v["tree_edit_count"], 0);
    assert_eq!(v["repos"][0]["status"], "in_sync");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn webhooks_usage_errors_exit_2_with_error_json() {
    let dup = bin()
        .args([
            "webhooks",
            "verify",
            "--secret-file",
            "a",
            "--secret-file",
            "b",
            "--signature",
            "sha256=00",
            "--payload",
            "p",
            "--json",
        ])
        .output()
        .expect("run duplicate flag");
    assert_eq!(dup.status.code(), Some(2));
    let dv: Value = serde_json::from_slice(&dup.stderr).unwrap();
    assert!(dv.get("error").is_some());

    let bad_role = bin()
        .args([
            "--role",
            "bogus-role",
            "webhooks",
            "verify",
            "--secret-file",
            "a",
            "--signature",
            "sha256=00",
            "--payload",
            "p",
            "--json",
        ])
        .output()
        .expect("run invalid role");
    assert_eq!(bad_role.status.code(), Some(2));
    let rv: Value = serde_json::from_slice(&bad_role.stderr).unwrap();
    assert!(rv.get("error").is_some());

    let bad_hour = bin()
        .args([
            "webhooks",
            "backfill-plan",
            "--webhooks",
            "w.json",
            "--polled",
            "p.json",
            "--now",
            "10",
            "--nightly-hour",
            "24",
            "--json",
        ])
        .output()
        .expect("run bad nightly hour");
    assert_eq!(bad_hour.status.code(), Some(2));
}

#[test]
fn carbon_webhooks_backfill_plan_rejects_map_key_repo_mismatch() {
    let dir = temp_dir("sw-wh-backfill-map-mismatch");
    let wh_path = dir.join("webhooks.json");
    let polled_path = dir.join("polled.json");

    let wh = json!({
        "org/alpha": empty_snapshot("org/BETA", 100)
    });
    let polled = json!([empty_snapshot("org/alpha", 200)]);

    write_json(&wh_path, &wh);
    write_json(&polled_path, &polled);

    let out = bin()
        .args([
            "webhooks",
            "backfill-plan",
            "--webhooks",
            wh_path.to_str().unwrap(),
            "--polled",
            polled_path.to_str().unwrap(),
            "--now",
            "300",
            "--nightly-hour",
            "3",
            "--json",
        ])
        .output()
        .expect("run webhooks backfill-plan map mismatch");

    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stderr).expect("parse mismatch json");
    assert_eq!(v["error"]["code"], "refused");
    let _ = fs::remove_dir_all(&dir);
}
