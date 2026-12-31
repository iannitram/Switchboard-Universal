use switchboard_core::sky::galaxy::{compute_galaxy_orbits, is_galaxy_centre, GalaxyRing};
use switchboard_core::sky::priority::PriorityCopy;
use switchboard_core::CoreError;

#[test]
fn centre_project_sits_at_zero_and_priority_distances_strictly_increase() {
    let copy = PriorityCopy {
        updated_at: 1_700_000_000,
        order: vec![
            "org/Switchboard-Universal".to_string(),
            "org/app-one".to_string(),
            "org/app-two".to_string(),
            "org/app-three".to_string(),
            "org/app-four".to_string(),
            "org/app-five".to_string(),
        ],
        picked: true,
    };
    let known = vec![
        "org/unlisted-z".to_string(),
        "org/unlisted-a".to_string(),
        "org/app-one".to_string(),
    ];

    let report = compute_galaxy_orbits(Some(&copy), &known, 1_705_000_000).expect("orbits ok");
    assert!(!report.stale_priority);
    assert_eq!(
        report.unlisted_repos,
        vec!["org/unlisted-a".to_string(), "org/unlisted-z".to_string()]
    );
    assert_eq!(report.orbits.len(), 8);

    assert!(report.orbits[0].is_centre);
    assert_eq!(report.orbits[0].ring, GalaxyRing::CoreCentre);
    assert_eq!(report.orbits[0].distance_from_centre, 0.0);

    for pair in report.orbits.windows(2) {
        assert!(
            pair[1].distance_from_centre > pair[0].distance_from_centre,
            "expected monotonic radial distance: {:?} vs {:?}",
            pair[0],
            pair[1]
        );
    }

    assert_eq!(report.orbits[1].ring, GalaxyRing::InnerCore);
    assert_eq!(report.orbits[3].ring, GalaxyRing::InnerCore);
    assert_eq!(report.orbits[4].ring, GalaxyRing::MidDisc);
    assert_eq!(report.orbits[6].ring, GalaxyRing::OuterRim);
    assert_eq!(report.orbits[7].ring, GalaxyRing::OuterRim);
}

#[test]
fn unpicked_old_copy_flags_stale_priority_and_detects_centre_names() {
    assert!(is_galaxy_centre("org/switchboard"));
    assert!(is_galaxy_centre("org/Switchboard-Universal"));
    assert!(!is_galaxy_centre("org/switchboard-plugin"));

    let copy = PriorityCopy {
        updated_at: 1_700_000_000,
        order: vec!["org/alpha".to_string()],
        picked: false,
    };
    let later = 1_700_000_000 + 10 * 86_400;
    let report = compute_galaxy_orbits(Some(&copy), &[], later).unwrap();
    assert!(report.stale_priority);
    assert_eq!(report.priority_age_days, Some(10));
}

#[test]
fn carbon_galaxy_rejects_case_insensitive_duplicates_and_bad_slugs() {
    let dup_copy = PriorityCopy {
        updated_at: 1_700_000_000,
        order: vec!["org/Alpha".to_string(), "org/alpha".to_string()],
        picked: true,
    };
    let res_prio = compute_galaxy_orbits(Some(&dup_copy), &[], 1_700_000_100);
    assert!(matches!(res_prio, Err(CoreError::Refused(_))));

    let dup_known = vec!["org/beta".to_string(), "ORG/BETA".to_string()];
    let res_known = compute_galaxy_orbits(None, &dup_known, 1_700_000_100);
    assert!(matches!(res_known, Err(CoreError::Refused(_))));
}
