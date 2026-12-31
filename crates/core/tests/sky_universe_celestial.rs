use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::sky::universe::{
    classify_project_celestial_body, classify_universe, CelestialBody, CelestialStage,
};
use switchboard_core::CoreError;

fn make_issue(number: u64, state: &str, milestone: Option<&str>, labels: &[&str]) -> Issue {
    Issue {
        number,
        title: format!("Issue {number}"),
        state: state.to_string(),
        labels: labels.iter().map(|l| (*l).to_string()).collect(),
        milestone: milestone.map(str::to_string),
        body: String::new(),
        closed_by_pr: None,
    }
}

fn base_snapshot(repo: &str) -> RepoSnapshot {
    RepoSnapshot {
        repo: repo.to_string(),
        ..RepoSnapshot::default()
    }
}

#[test]
fn explicit_stages_map_to_expected_celestial_bodies() {
    let cases = [
        (
            "proposal",
            CelestialStage::Proposal,
            CelestialBody::GasCloud,
        ),
        (
            "grilling",
            CelestialStage::Grilling,
            CelestialBody::CondensingNebula,
        ),
        ("spec", CelestialStage::Spec, CelestialBody::Protostar),
        (
            "roadmap",
            CelestialStage::Roadmap,
            CelestialBody::ProtoplanetaryDisk,
        ),
        (
            "dev-loop",
            CelestialStage::DevLoop,
            CelestialBody::MainSequenceSystem,
        ),
        (
            "release-1.0",
            CelestialStage::Release1,
            CelestialBody::LitStarCluster,
        ),
        (
            "post-1.0",
            CelestialStage::Post1,
            CelestialBody::ExpandingSupergiant,
        ),
        (
            "parked",
            CelestialStage::Parked,
            CelestialBody::DormantAsteroid,
        ),
    ];

    for (token, expected_stage, expected_body) in cases {
        let mut snap = base_snapshot("org/project-a");
        let stage_line = format!("Stage: {token}");
        let md_lines = [
            "# Roadmap",
            "",
            "Updated: 2026-12-31",
            stage_line.as_str(),
            "",
            "features:",
            "- core: Core (release: 1.0)",
            "",
        ];
        snap.roadmap_md = Some(md_lines.join("\n"));
        let got = classify_project_celestial_body(&snap).expect("classify ok");
        assert_eq!(got.stage, expected_stage);
        assert_eq!(got.body, expected_body);
        assert!(got.explicit_stage);
    }
}

#[test]
fn archived_flag_overrides_explicit_roadmap_stage() {
    let mut snap = base_snapshot("org/old-app");
    snap.archived = true;
    snap.roadmap_md = Some("Updated: 2026-12-31\nStage: dev-loop\n".to_string());

    let got = classify_project_celestial_body(&snap).expect("classify archived");
    assert_eq!(got.stage, CelestialStage::Archived);
    assert_eq!(got.body, CelestialBody::RemnantDwarf);
    assert!(!got.explicit_stage);
}

#[test]
fn heuristic_derives_proposal_dev_loop_release1_and_post1() {
    let empty = base_snapshot("org/new-idea");
    let c_empty = classify_project_celestial_body(&empty).unwrap();
    assert_eq!(c_empty.stage, CelestialStage::Proposal);
    assert_eq!(c_empty.body, CelestialBody::GasCloud);

    let mut dev = base_snapshot("org/active-app");
    let dev_md = "Updated: 2026-12-31\n\nfeatures:\n- core: Core (release: 1.0)\n";
    dev.roadmap_md = Some(dev_md.to_string());
    dev.issues = vec![
        make_issue(1, "closed", Some("1.0"), &["feature:core"]),
        make_issue(2, "open", Some("1.0"), &["feature:core"]),
    ];
    let c_dev = classify_project_celestial_body(&dev).unwrap();
    assert_eq!(c_dev.stage, CelestialStage::DevLoop);
    assert_eq!(c_dev.body, CelestialBody::MainSequenceSystem);
    assert!((c_dev.brightness - 0.5).abs() < 1e-9);

    let mut rel1 = base_snapshot("org/shipped-v1");
    let rel1_lines = [
        "Updated: 2026-12-31",
        "",
        "features:",
        "- core: Core (release: 1.0)",
        "- sync: Sync (release: after-1.0)",
        "",
    ];
    rel1.roadmap_md = Some(rel1_lines.join("\n"));
    rel1.issues = vec![make_issue(1, "closed", Some("1.0"), &["feature:core"])];
    let c_rel1 = classify_project_celestial_body(&rel1).unwrap();
    assert_eq!(c_rel1.stage, CelestialStage::Release1);
    assert_eq!(c_rel1.body, CelestialBody::LitStarCluster);

    let mut post1 = rel1.clone();
    let after_issue = make_issue(2, "open", Some("After 1.0"), &["feature:sync"]);
    post1.issues.push(after_issue);
    let c_post1 = classify_project_celestial_body(&post1).unwrap();
    assert_eq!(c_post1.stage, CelestialStage::Post1);
    assert_eq!(c_post1.body, CelestialBody::ExpandingSupergiant);
}

#[test]
fn carbon_universe_rejects_bad_repo_slugs_and_case_insensitive_duplicates() {
    for bad in ["", "bad", "org/a/b", "org/..", " org/a", "org/a\nb"] {
        let snap = base_snapshot(bad);
        let res = classify_project_celestial_body(&snap);
        assert!(matches!(res, Err(CoreError::Refused(_))));
    }

    let s1 = base_snapshot("org/Alpha");
    let s2 = base_snapshot("org/alpha");
    let dup = classify_universe(&[s1, s2]);
    assert!(matches!(dup, Err(CoreError::Refused(_))));
}
