use switchboard_core::github::Issue;
use switchboard_core::workloop::sky_readiness::{
    annotate_sky_readiness, price_longest_chain, readiness_badge_color, ChainPricingConfig,
};
use switchboard_core::workloop::{LockedCheck, ReadinessLevel, StarSpec};
use switchboard_core::CoreError;

fn make_issue(number: u64, state: &str, labels: &[&str], body: &str) -> Issue {
    Issue {
        number,
        title: format!("Issue #{number}"),
        state: state.to_string(),
        labels: labels.iter().map(|s| (*s).to_string()).collect(),
        milestone: None,
        body: body.to_string(),
        closed_by_pr: None,
    }
}

fn make_spec(issue: u64, size: &str, files: &[&str], brief_extra: &str) -> StarSpec {
    StarSpec {
        repo: "org/alpha".to_string(),
        issue,
        node_id: Some(format!("star-{issue}")),
        title: format!("Star #{issue}"),
        size: size.to_string(),
        brief: format!("Implement star {issue}. {brief_extra}"),
        files_allowed: files.iter().map(|s| (*s).to_string()).collect(),
        locked_test_files: vec!["crates/core/tests/smoke.rs".to_string()],
        code_map_modules: vec!["core".to_string()],
        checks: vec![LockedCheck {
            name: "test".to_string(),
            command: "cargo test".to_string(),
            required_for_good: true,
        }],
    }
}

#[test]
fn badge_colors_match_all_readiness_levels() {
    assert_eq!(readiness_badge_color(ReadinessLevel::ReadyLocal), "emerald");
    assert_eq!(readiness_badge_color(ReadinessLevel::NeedsSplit), "amber");
    assert_eq!(readiness_badge_color(ReadinessLevel::NeedsCloud), "sky");
    assert_eq!(readiness_badge_color(ReadinessLevel::MissingSpec), "slate");
}

#[test]
fn annotate_sky_readiness_orders_open_issues_and_marks_missing_specs() {
    let issues = vec![
        make_issue(3, "open", &["size:easy"], ""),
        make_issue(1, "open", &["size:medium"], ""),
        make_issue(2, "closed", &[], ""),
    ];
    let specs = vec![make_spec(1, "medium", &["src/lib.rs"], "")];
    let code_map = "src/lib.rs: 40 lines";

    let annotated = annotate_sky_readiness(&issues, &specs, code_map, 32_768)
        .expect("annotation should succeed");
    assert_eq!(annotated.len(), 2);
    assert_eq!(annotated[0].issue, 1);
    assert_eq!(annotated[0].level, ReadinessLevel::ReadyLocal);
    assert_eq!(annotated[0].badge_color, "emerald");
    assert_eq!(annotated[1].issue, 3);
    assert_eq!(annotated[1].level, ReadinessLevel::MissingSpec);
    assert_eq!(annotated[1].badge_color, "slate");
    assert_eq!(annotated[1].brief_bytes, 0);
    assert_eq!(annotated[1].ghost_split_count, 0);
}

#[test]
fn price_longest_chain_estimates_local_hours_and_missing_spec_fallback() {
    let issues = vec![
        make_issue(1, "open", &["size:easy"], ""),
        make_issue(2, "open", &["size:hard"], "Blocked by #1"),
        make_issue(3, "open", &[], "Blocked by #2"),
        make_issue(4, "open", &["size:hard"], ""),
    ];
    let specs = vec![
        make_spec(1, "easy", &["src/a.rs"], ""),
        make_spec(2, "hard", &["src/b.rs"], ""),
    ];
    let pricing = ChainPricingConfig::default();

    let estimate = price_longest_chain(&issues, &specs, "src/a.rs\nsrc/b.rs", 65_536, &pricing)
        .expect("chain pricing should succeed");
    assert_eq!(estimate.chain_issues, vec![1, 2, 3]);
    assert_eq!(estimate.local_ready_stars, 1);
    assert_eq!(estimate.cloud_or_split_stars, 1);
    assert_eq!(estimate.missing_spec_stars, 1);
    assert_eq!(estimate.total_qwen_hours, pricing.qwen_hours_easy);
    assert_eq!(
        estimate.paid_fallback_usd,
        pricing.cloud_usd_hard + pricing.cloud_usd_medium
    );
}

#[test]
fn refuses_zero_window_duplicate_specs_and_invalid_pricing() {
    let issues = vec![make_issue(1, "open", &[], "")];
    let specs = vec![
        make_spec(1, "", &["a.rs"], ""),
        make_spec(1, "", &["a.rs"], ""),
    ];

    assert!(matches!(
        annotate_sky_readiness(&issues, &[], "", 0),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        annotate_sky_readiness(&issues, &specs, "", 8_192),
        Err(CoreError::Refused(_))
    ));

    let bad_pricing = ChainPricingConfig {
        cloud_usd_medium: -0.5,
        ..ChainPricingConfig::default()
    };
    assert!(matches!(
        price_longest_chain(&issues, &[], "", 8_192, &bad_pricing),
        Err(CoreError::Refused(_))
    ));

    let nan_pricing = ChainPricingConfig {
        qwen_hours_hard: f64::NAN,
        ..ChainPricingConfig::default()
    };
    assert!(matches!(
        price_longest_chain(&issues, &[], "", 8_192, &nan_pricing),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_regression_duplicate_issues_and_cost_overflow_refused() {
    let dup_issues = vec![
        make_issue(1, "open", &[], ""),
        make_issue(1, "open", &[], ""),
    ];
    assert!(matches!(
        annotate_sky_readiness(&dup_issues, &[], "", 8_192),
        Err(CoreError::Refused(_))
    ));

    let chain = vec![
        make_issue(1, "open", &[], ""),
        make_issue(2, "open", &[], "Blocked by #1"),
    ];
    let huge = ChainPricingConfig {
        cloud_usd_medium: f64::MAX,
        ..ChainPricingConfig::default()
    };
    assert!(matches!(
        price_longest_chain(&chain, &[], "", 8_192, &huge),
        Err(CoreError::Refused(_))
    ));
}
