use switchboard_core::github::{Issue, PullRequest, RepoSnapshot};
use switchboard_core::sky::prompt_panel::{
    build_project_prompt_packet, PromptPanelInput, DEFAULT_PROMPT_PANEL_MAX_BYTES,
};
use switchboard_core::sky::universe::{CelestialBody, CelestialStage};
use switchboard_core::CoreError;

fn sample_snapshot() -> RepoSnapshot {
    RepoSnapshot {
        repo: "org/wayfinder".to_string(),
        roadmap_md: Some(
            "Updated: 2026-12-31\n\nfeatures:\n- core: Core map (release: 1.0)\n".to_string(),
        ),
        code_map_md: Some(
            "Updated: 2026-12-31\n\nreuses:\n- craft-libs: atomic writes\n".to_string(),
        ),
        issues: vec![
            Issue {
                number: 12,
                title: "Add prompt panel\x1b[31m".to_string(),
                state: "open".to_string(),
                labels: vec!["feature:core".to_string(), "size:medium".to_string()],
                milestone: Some("1.0".to_string()),
                body: "Wire the current project into the front door.".to_string(),
                closed_by_pr: None,
            },
            Issue {
                number: 15,
                title: "Orphan issue without feature".to_string(),
                state: "open".to_string(),
                labels: vec![],
                milestone: Some("1.0".to_string()),
                body: String::new(),
                closed_by_pr: None,
            },
        ],
        pulls: vec![PullRequest {
            number: 44,
            title: "Implement panel".to_string(),
            state: "open".to_string(),
            ci_on_head: "success".to_string(),
            ..PullRequest::default()
        }],
        ..RepoSnapshot::default()
    }
}

#[test]
fn builds_full_project_context_packet_and_strips_terminal_escapes() {
    let snap = sample_snapshot();
    let packet = build_project_prompt_packet(&PromptPanelInput {
        snapshot: &snap,
        focused_issue: Some(12),
        galaxy_distance: Some(0.20),
        priority_rank: Some(1),
        today_iso: "2026-12-31",
        user_ask: "What blocks 1.0 right now?",
        max_bytes: DEFAULT_PROMPT_PANEL_MAX_BYTES,
    })
    .expect("build packet");

    assert_eq!(packet.repo, "org/wayfinder");
    assert_eq!(packet.stage, CelestialStage::DevLoop);
    assert_eq!(packet.body, CelestialBody::MainSequenceSystem);
    assert_eq!(packet.open_issues, 2);
    assert_eq!(packet.open_prs, 1);
    assert_eq!(packet.drift_count, 1);
    assert_eq!(packet.reuse_repos, vec!["craft-libs".to_string()]);
    assert!(!packet.truncated);
    assert!(!packet.prompt.contains('\x1b'));
    assert!(packet.prompt.contains("## Focused Star"));
    assert!(packet.prompt.contains("What blocks 1.0 right now?"));
}

#[test]
fn truncates_optional_lists_on_utf8_boundaries_while_keeping_ask_whole() {
    let mut snap = sample_snapshot();
    for n in 20..80 {
        snap.issues.push(Issue {
            number: n,
            title: format!("Star {n} 日本語🚀 details"),
            state: "open".to_string(),
            labels: vec!["feature:core".to_string()],
            milestone: Some("1.0".to_string()),
            body: String::new(),
            closed_by_pr: None,
        });
    }

    let packet = build_project_prompt_packet(&PromptPanelInput {
        snapshot: &snap,
        focused_issue: Some(12),
        galaxy_distance: Some(0.12),
        priority_rank: Some(0),
        today_iso: "2026-12-31",
        user_ask: "Summarize the next three stars.",
        max_bytes: 700,
    })
    .expect("truncated packet");

    assert!(packet.truncated);
    assert!(packet.used_bytes <= 700);
    assert!(packet.prompt.contains("Summarize the next three stars."));
}

#[test]
fn carbon_prompt_panel_refuses_missing_focus_empty_ask_or_invalid_distance() {
    let snap = sample_snapshot();

    assert!(matches!(
        build_project_prompt_packet(&PromptPanelInput {
            snapshot: &snap,
            focused_issue: Some(999),
            galaxy_distance: None,
            priority_rank: None,
            today_iso: "2026-12-31",
            user_ask: "Hello",
            max_bytes: 2048,
        }),
        Err(CoreError::Refused(_))
    ));

    assert!(matches!(
        build_project_prompt_packet(&PromptPanelInput {
            snapshot: &snap,
            focused_issue: None,
            galaxy_distance: None,
            priority_rank: None,
            today_iso: "2026-12-31",
            user_ask: "   \n\t  ",
            max_bytes: 2048,
        }),
        Err(CoreError::Refused(_))
    ));

    assert!(matches!(
        build_project_prompt_packet(&PromptPanelInput {
            snapshot: &snap,
            focused_issue: None,
            galaxy_distance: Some(1.5),
            priority_rank: None,
            today_iso: "2026-12-31",
            user_ask: "Check orbit",
            max_bytes: 2048,
        }),
        Err(CoreError::Refused(_))
    ));
}
