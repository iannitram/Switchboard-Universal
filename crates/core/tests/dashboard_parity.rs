use switchboard_core::dashboard::{
    check_retirement_gate, evaluate_dashboard_parity, DashboardSurface, OwnerRetirementApproval,
    ParityAuditReport, RetirementScope, SurfaceStatus, INITIAL_PARITY_MACHINE, REQUIRED_SURFACES,
    RUN_RULE_NEVER_RETIRE_DATE,
};

fn all_ready_statuses(age_minutes: i64) -> Vec<SurfaceStatus> {
    REQUIRED_SURFACES
        .iter()
        .map(|&surface| SurfaceStatus {
            surface,
            parity_verified: true,
            age_minutes: Some(age_minutes),
            blocking_gap: None,
        })
        .collect()
}

fn ready_report(machine: &str) -> ParityAuditReport {
    evaluate_dashboard_parity(machine, 60, &all_ready_statuses(15)).expect("ready report")
}

fn everywhere_approval(date: &str, confirmed: bool) -> OwnerRetirementApproval {
    OwnerRetirementApproval {
        approved_date: date.to_string(),
        confirmed_yes_again: confirmed,
        scope: RetirementScope::Everywhere,
    }
}

#[test]
fn z13_alias_normalizes_to_strix_halo() {
    let report =
        evaluate_dashboard_parity("Z13", 60, &all_ready_statuses(10)).expect("audit succeeds");
    assert_eq!(report.machine, INITIAL_PARITY_MACHINE);
    assert!(report.ready);
    assert!(report.missing_surfaces.is_empty());
    assert!(report.stale_surfaces.is_empty());
    assert!(report.gaps.is_empty());
}

#[test]
fn rejects_empty_machine_and_non_positive_max_age() {
    let statuses = all_ready_statuses(5);
    assert!(evaluate_dashboard_parity("", 60, &statuses).is_err());
    assert!(evaluate_dashboard_parity("   ", 60, &statuses).is_err());
    assert!(evaluate_dashboard_parity("strix\nhalo", 60, &statuses).is_err());
    assert!(evaluate_dashboard_parity("strix-halo", 0, &statuses).is_err());
    assert!(evaluate_dashboard_parity("strix-halo", -5, &statuses).is_err());
}

#[test]
fn flags_missing_unverified_stale_and_gapped_surfaces() {
    let statuses = vec![
        SurfaceStatus {
            surface: DashboardSurface::Sky,
            parity_verified: true,
            age_minutes: Some(5),
            blocking_gap: None,
        },
        SurfaceStatus {
            surface: DashboardSurface::Waiting,
            parity_verified: false,
            age_minutes: Some(5),
            blocking_gap: None,
        },
        SurfaceStatus {
            surface: DashboardSurface::Reports,
            parity_verified: true,
            age_minutes: Some(90),
            blocking_gap: None,
        },
        SurfaceStatus {
            surface: DashboardSurface::Budget,
            parity_verified: true,
            age_minutes: None,
            blocking_gap: Some("delta mismatch".to_string()),
        },
        SurfaceStatus {
            surface: DashboardSurface::Loadout,
            parity_verified: true,
            age_minutes: Some(-1),
            blocking_gap: None,
        },
    ];

    let report = evaluate_dashboard_parity("strix-halo", 60, &statuses).expect("audit succeeds");
    assert!(!report.ready);
    assert_eq!(
        report.missing_surfaces,
        vec![DashboardSurface::Waiting, DashboardSurface::Frontdoor]
    );
    assert_eq!(
        report.stale_surfaces,
        vec![
            DashboardSurface::Reports,
            DashboardSurface::Budget,
            DashboardSurface::Loadout
        ]
    );
    assert_eq!(
        report.gaps,
        vec![(DashboardSurface::Budget, "delta mismatch".to_string())]
    );
}

#[test]
fn refuses_missing_or_unconfirmed_owner_approval() {
    let reports = vec![ready_report("strix-halo")];
    let scope = RetirementScope::MachineOnly("strix-halo".to_string());

    assert!(check_retirement_gate(&scope, &reports, None).is_err());

    let unconfirmed = OwnerRetirementApproval {
        approved_date: "2026-11-09".to_string(),
        confirmed_yes_again: false,
        scope: RetirementScope::MachineOnly("Z13".to_string()),
    };
    assert!(check_retirement_gate(&scope, &reports, Some(&unconfirmed)).is_err());
}

#[test]
fn refuses_approval_date_on_or_before_run_rule_or_invalid_date() {
    let reports = vec![ready_report("strix-halo")];
    let scope = RetirementScope::MachineOnly("strix-halo".to_string());

    for bad_date in [
        RUN_RULE_NEVER_RETIRE_DATE,
        "2026-11-07",
        "2026-13-01",
        "2026-02-29",
        "2026-11-9",
        "not-a-date",
    ] {
        let approval = everywhere_approval(bad_date, true);
        assert!(
            check_retirement_gate(&scope, &reports, Some(&approval)).is_err(),
            "expected refusal for date {bad_date}"
        );
    }
}

#[test]
fn requires_strix_halo_parity_before_other_machines() {
    let approval = everywhere_approval("2026-11-09", true);
    let target = RetirementScope::MachineOnly("desktop-3090ti".to_string());

    let only_desktop = vec![ready_report("desktop-3090ti")];
    assert!(check_retirement_gate(&target, &only_desktop, Some(&approval)).is_err());

    let not_ready_z13 = evaluate_dashboard_parity(
        "strix-halo",
        60,
        &[SurfaceStatus {
            surface: DashboardSurface::Sky,
            parity_verified: true,
            age_minutes: Some(5),
            blocking_gap: None,
        }],
    )
    .expect("report");
    assert!(check_retirement_gate(
        &target,
        &[not_ready_z13, ready_report("desktop-3090ti")],
        Some(&approval)
    )
    .is_err());

    let both_ready = vec![ready_report("Z13"), ready_report("desktop-3090ti")];
    assert!(check_retirement_gate(&target, &both_ready, Some(&approval)).is_ok());
}

#[test]
fn machine_only_approval_cannot_retire_everywhere_or_other_machine() {
    let reports = vec![ready_report("strix-halo"), ready_report("mac-mini")];
    let z13_approval = OwnerRetirementApproval {
        approved_date: "2026-11-09".to_string(),
        confirmed_yes_again: true,
        scope: RetirementScope::MachineOnly("Z13".to_string()),
    };

    assert!(check_retirement_gate(
        &RetirementScope::MachineOnly("strix-halo".to_string()),
        &reports,
        Some(&z13_approval)
    )
    .is_ok());
    assert!(check_retirement_gate(
        &RetirementScope::MachineOnly("mac-mini".to_string()),
        &reports,
        Some(&z13_approval)
    )
    .is_err());
    assert!(
        check_retirement_gate(&RetirementScope::Everywhere, &reports, Some(&z13_approval)).is_err()
    );
}

#[test]
fn everywhere_retirement_succeeds_only_when_all_reports_ready_and_approved() {
    let approval = everywhere_approval("2026-11-10", true);
    let scope = RetirementScope::Everywhere;

    assert!(check_retirement_gate(&scope, &[], Some(&approval)).is_err());

    let not_ready_mac = evaluate_dashboard_parity("mac-mini", 60, &[]).expect("report");
    assert!(check_retirement_gate(
        &scope,
        &[ready_report("strix-halo"), not_ready_mac],
        Some(&approval)
    )
    .is_err());

    let missing_initial = vec![ready_report("mac-mini")];
    assert!(check_retirement_gate(&scope, &missing_initial, Some(&approval)).is_err());

    let all_ready = vec![
        ready_report("strix-halo"),
        ready_report("desktop-3090ti"),
        ready_report("mac-mini"),
    ];
    assert!(check_retirement_gate(&scope, &all_ready, Some(&approval)).is_ok());
}

#[test]
fn refuses_forged_ready_report_with_missing_or_stale_surfaces() {
    let mut forged = ready_report("strix-halo");
    forged.missing_surfaces.push(DashboardSurface::Sky);
    let approval = everywhere_approval("2026-11-10", true);
    assert!(check_retirement_gate(
        &RetirementScope::MachineOnly("strix-halo".to_string()),
        &[forged],
        Some(&approval)
    )
    .is_err());
}
