use std::cell::RefCell;

use switchboard_core::abilities::{AbilitiesIndex, Ability};
use switchboard_core::relay::{
    handle_wake_and_pull, parse_wake_ping, QueuedRelayJob, RelayDecision, RelayJobRunner,
    RelayJobSource, WakeInbox, WakePing,
};
use switchboard_core::CoreError;

struct StaticSource {
    jobs: Vec<QueuedRelayJob>,
}

impl RelayJobSource for StaticSource {
    fn pull_pending_jobs(&self) -> Result<Vec<QueuedRelayJob>, CoreError> {
        Ok(self.jobs.clone())
    }
}

struct RecordingRunner {
    executed: RefCell<Vec<String>>,
    exit_code: i32,
}

impl RecordingRunner {
    fn new(exit_code: i32) -> Self {
        Self {
            executed: RefCell::new(Vec::new()),
            exit_code,
        }
    }
}

impl RelayJobRunner for RecordingRunner {
    fn run_fleet_job(&self, job: &QueuedRelayJob) -> Result<i32, CoreError> {
        self.executed.borrow_mut().push(job.id.clone());
        Ok(self.exit_code)
    }
}

fn sample_abilities() -> AbilitiesIndex {
    AbilitiesIndex {
        entries: vec![Ability {
            id: "check".to_string(),
            label: "Run checks".to_string(),
            needs: vec!["cargo".to_string()],
            request: true,
            first: vec![],
            writes: false,
        }],
        ..AbilitiesIndex::default()
    }
}

#[test]
fn parse_wake_ping_accepts_minimal_payload() {
    let raw = r#"{"sender":"switchboard-primary","sent_at":1700000000,"nonce":"n-001"}"#;
    let ping = parse_wake_ping(raw).expect("valid wake ping must parse");
    assert_eq!(
        ping,
        WakePing {
            sender: "switchboard-primary".to_string(),
            sent_at: 1_700_000_000,
            nonce: "n-001".to_string(),
        }
    );
}

#[test]
fn parse_wake_ping_rejects_command_and_extra_fields() {
    let cases = [
        r#"{"sender":"s","sent_at":100,"nonce":"n1","command":"rm -rf /"}"#,
        r#"{"sender":"s","sent_at":100,"nonce":"n2","cmd":"echo hi"}"#,
        r#"{"sender":"s","sent_at":100,"nonce":"n3","shell":"sh"}"#,
        r#"{"sender":"s","sent_at":100,"nonce":"n4","args":["-c","id"]}"#,
        r#"{"sender":"s","sent_at":100,"nonce":"n5","extra":true}"#,
    ];

    for raw in cases {
        let err = parse_wake_ping(raw).expect_err("extra/command field must be rejected");
        assert!(
            matches!(err, CoreError::Refused(_)),
            "expected Refused, got {err:?}"
        );
    }
}

#[test]
fn parse_wake_ping_rejects_empty_and_control_chars() {
    let cases = [
        r#"{"sender":"","sent_at":100,"nonce":"n1"}"#,
        r#"{"sender":"s","sent_at":100,"nonce":"   "}"#,
        r#"{"sender":"s\n1","sent_at":100,"nonce":"n1"}"#,
        r#"{"sender":"s","sent_at":100,"nonce":"n\t1"}"#,
    ];

    for raw in cases {
        let err = parse_wake_ping(raw).expect_err("invalid field must be rejected");
        assert!(matches!(err, CoreError::Refused(_)));
    }
}

#[test]
fn wake_inbox_filters_replays_and_skew() {
    let mut inbox = WakeInbox::new(60, 2);
    let now = 1_700_000_100;

    let p1 = WakePing {
        sender: "node-a".to_string(),
        sent_at: now - 30,
        nonce: "nonce-1".to_string(),
    };
    assert!(inbox.accept(&p1, now).unwrap());
    assert!(!inbox.accept(&p1, now).unwrap());

    let stale = WakePing {
        sender: "node-a".to_string(),
        sent_at: now - 61,
        nonce: "nonce-stale".to_string(),
    };
    assert!(matches!(
        inbox.accept(&stale, now),
        Err(CoreError::Refused(_))
    ));

    let future = WakePing {
        sender: "node-a".to_string(),
        sent_at: now + 61,
        nonce: "nonce-future".to_string(),
    };
    assert!(matches!(
        inbox.accept(&future, now),
        Err(CoreError::Refused(_))
    ));

    let p2 = WakePing {
        sender: "node-a".to_string(),
        sent_at: now,
        nonce: "nonce-2".to_string(),
    };
    let p3 = WakePing {
        sender: "node-a".to_string(),
        sent_at: now,
        nonce: "nonce-3".to_string(),
    };
    assert!(inbox.accept(&p2, now).unwrap());
    assert!(inbox.accept(&p3, now).unwrap());
    assert!(inbox.accept(&p1, now).unwrap());
}

#[test]
fn handle_wake_and_pull_enforces_safety_rules_and_machine_aliases() {
    let abilities = sample_abilities();
    let source = StaticSource {
        jobs: vec![
            QueuedRelayJob {
                id: "job-raw-shell".to_string(),
                kind: "check".to_string(),
                repo: "org/repo".to_string(),
                issue: Some(1),
                never_on: vec![],
                needs: vec![],
                raw_shell: Some("echo unsafe".to_string()),
            },
            QueuedRelayJob {
                id: "job-unknown".to_string(),
                kind: "unlisted-action".to_string(),
                repo: "org/repo".to_string(),
                issue: Some(2),
                never_on: vec![],
                needs: vec![],
                raw_shell: None,
            },
            QueuedRelayJob {
                id: "job-excluded".to_string(),
                kind: "check".to_string(),
                repo: "org/repo".to_string(),
                issue: Some(3),
                never_on: vec!["Z13".to_string()],
                needs: vec![],
                raw_shell: None,
            },
            QueuedRelayJob {
                id: "job-missing-need".to_string(),
                kind: "check".to_string(),
                repo: "org/repo".to_string(),
                issue: Some(4),
                never_on: vec![],
                needs: vec!["gpu".to_string()],
                raw_shell: None,
            },
            QueuedRelayJob {
                id: "job-ok".to_string(),
                kind: "check".to_string(),
                repo: "org/repo".to_string(),
                issue: Some(5),
                never_on: vec!["other-machine".to_string()],
                needs: vec![],
                raw_shell: None,
            },
        ],
    };

    let runner = RecordingRunner::new(0);
    let available = vec!["cargo".to_string()];
    let decisions = handle_wake_and_pull("strix-halo", &abilities, &available, &source, &runner)
        .expect("pull should succeed");

    assert_eq!(
        decisions,
        vec![
            RelayDecision::RejectedRawShell {
                job_id: "job-raw-shell".to_string(),
            },
            RelayDecision::RejectedUnknownKind {
                job_id: "job-unknown".to_string(),
                kind: "unlisted-action".to_string(),
            },
            RelayDecision::SkippedExcludedMachine {
                job_id: "job-excluded".to_string(),
            },
            RelayDecision::SkippedUnmetNeeds {
                job_id: "job-missing-need".to_string(),
                missing: vec!["gpu".to_string()],
            },
            RelayDecision::Executed {
                job_id: "job-ok".to_string(),
                exit_code: 0,
            },
        ]
    );
    assert_eq!(*runner.executed.borrow(), vec!["job-ok".to_string()]);
}

#[test]
fn handle_wake_and_pull_refuses_blank_machine_or_job_identity() {
    let abilities = sample_abilities();
    let empty_source = StaticSource { jobs: vec![] };
    let runner = RecordingRunner::new(0);
    assert!(matches!(
        handle_wake_and_pull("   ", &abilities, &[], &empty_source, &runner),
        Err(CoreError::Refused(_))
    ));

    let bad_job_source = StaticSource {
        jobs: vec![QueuedRelayJob {
            id: "".to_string(),
            kind: "check".to_string(),
            repo: "org/repo".to_string(),
            issue: None,
            never_on: vec![],
            needs: vec![],
            raw_shell: None,
        }],
    };
    assert!(matches!(
        handle_wake_and_pull("strix-halo", &abilities, &[], &bad_job_source, &runner),
        Err(CoreError::Refused(_))
    ));
}
