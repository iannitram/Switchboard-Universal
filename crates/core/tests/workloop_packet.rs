use switchboard_core::workloop::handoff::{build_handoff, DiffStat, HandoffInput};
use switchboard_core::workloop::judge::{CheckOutcome, CheckValue, RoundJudgment};
use switchboard_core::workloop::packet::{
    build_catch_up_packet, extract_code_map_snippet, PacketError, PacketInputs,
};
use switchboard_core::workloop::{LockedCheck, StarSpec};

fn sample_star(brief: &str) -> StarSpec {
    StarSpec {
        repo: "org/app".to_string(),
        issue: 99,
        node_id: None,
        title: "Packet builder".to_string(),
        size: "S".to_string(),
        brief: brief.to_string(),
        files_allowed: vec!["crates/core/src/workloop/packet.rs".to_string()],
        locked_test_files: vec!["crates/core/tests/workloop_packet.rs".to_string()],
        code_map_modules: vec!["crates/core/src/workloop".to_string()],
        checks: vec![LockedCheck {
            name: "unit".to_string(),
            command: "cargo test".to_string(),
            required_for_good: true,
        }],
    }
}

#[test]
fn round_zero_packet_keeps_all_six_headings_with_sections_three_to_five_empty() {
    let star = sample_star("Build the catch-up packet.");
    let code_map = "```md\n- `crates/core/src/workloop/ignored.rs` fenced\n```\n- `crates/core/src/workloop/packet.rs` packet builder\n- `crates/core/src/other.rs` unrelated\n";
    let snippet = extract_code_map_snippet(code_map, &star.code_map_modules);
    assert!(snippet.contains("packet.rs"));
    assert!(!snippet.contains("ignored.rs"));
    assert!(!snippet.contains("other.rs"));

    let unknowns = vec![
        "Confirm window share".to_string(),
        "confirm   window share".to_string(),
    ];
    let pkt = build_catch_up_packet(&PacketInputs {
        star: &star,
        code_map_snippet: &snippet,
        round: 0,
        tries_left: 3,
        last_judgment: None,
        last_handoff: None,
        open_unknowns: &unknowns,
        owner_notes: &[],
        window_tokens: 1000,
        budget_share_pct: 50,
    })
    .unwrap();

    assert!(pkt.prompt.contains("## 1. Star brief"));
    assert!(pkt.prompt.contains(
        "## 3. Standing\n\n## 4. Handoff\n\n## 5. Failing output\n\n## 6. Open unknowns"
    ));
    assert_eq!(pkt.prompt.matches("Unknown:").count(), 1);
    assert!(pkt.missing_anchors.is_empty());
}

#[test]
fn round_n_packet_trims_failing_output_without_trimming_brief() {
    let star = sample_star("Keep this entire brief intact.");
    let big_output = "E".repeat(4000);
    let judgment = RoundJudgment {
        checks: vec![CheckOutcome {
            name: "unit".to_string(),
            status: CheckValue::NotGood,
            exit_code: 1,
            reason: "failed".to_string(),
            output_tail: big_output,
        }],
        fence_violations: Vec::new(),
    };
    let handoff = build_handoff(HandoffInput {
        star_id: "org/app#99",
        round: 1,
        lane: "local",
        model: "qwen",
        files_changed: &star.files_allowed,
        diff_stat: DiffStat {
            files_changed: 1,
            insertions: 10,
            deletions: 2,
        },
        judgment: &judgment,
        open_unknowns: &[],
        model_closing_lines: "Attempted fix.",
    });

    let pkt = build_catch_up_packet(&PacketInputs {
        star: &star,
        code_map_snippet: "- `crates/core/src/workloop/packet.rs`",
        round: 1,
        tries_left: 2,
        last_judgment: Some(&judgment),
        last_handoff: Some(&handoff),
        open_unknowns: &[],
        owner_notes: &[],
        window_tokens: 500, // 500 * 4 * 50% = 1000 bytes
        budget_share_pct: 50,
    })
    .unwrap();

    assert!(pkt.trimmed_failing_output);
    assert!(pkt.used_bytes <= pkt.budget_bytes);
    assert!(pkt.prompt.contains("Keep this entire brief intact."));
    assert!(pkt.prompt.contains("## 3. Standing\nRound: 1"));
    assert!(pkt.prompt.contains("## 4. Handoff\nStar: org/app#99"));
}

#[test]
fn oversized_brief_returns_error_instead_of_trimming() {
    let star = sample_star(&"B".repeat(2000));
    let err = build_catch_up_packet(&PacketInputs {
        star: &star,
        code_map_snippet: "",
        round: 0,
        tries_left: 3,
        last_judgment: None,
        last_handoff: None,
        open_unknowns: &[],
        owner_notes: &[],
        window_tokens: 100, // 200 byte budget
        budget_share_pct: 50,
    })
    .unwrap_err();

    assert!(matches!(err, PacketError::BriefExceedsBudget { .. }));
}
