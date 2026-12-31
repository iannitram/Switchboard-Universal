//! SKY-1, SKY-9 (`#376`): maps the project priority list into the 3D Sky galaxy
//! where priority rank determines radial distance from the galaxy's centre.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::clock::UnixSeconds;
use crate::sky::priority::{self, PriorityCopy};
use crate::sky::universe::validate_repo_slug;
use crate::CoreError;

/// Golden angle in radians (`pi * (3 - sqrt(5))`) used to separate constellation orbits.
pub const GALAXY_GOLDEN_ANGLE_RAD: f64 = 2.399_963_229_728_653;

/// Concentric radial band in the Sky galaxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalaxyRing {
    /// Switchboard itself at the black-hole centre (`distance_from_centre == 0.0`).
    CoreCentre,
    /// Top 3 picked priority repositories (`0.12 ..= 0.28`).
    InnerCore,
    /// Remaining picked priority repositories (`0.38 ..= 0.78`).
    MidDisc,
    /// Known snapshots not listed in `priority.json` (`0.84 ..= 0.98`).
    OuterRim,
}

/// Computed galaxy coordinates for one repository constellation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GalaxyOrbit {
    pub repo: String,
    pub priority_rank: Option<usize>,
    pub ring: GalaxyRing,
    pub distance_from_centre: f64,
    pub angle_rad: f64,
    pub scale: f64,
    pub is_centre: bool,
}

/// Full galaxy layout report combining picked priority order and known snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GalaxyLayoutReport {
    pub orbits: Vec<GalaxyOrbit>,
    pub unlisted_repos: Vec<String>,
    pub priority_age_days: Option<i64>,
    pub stale_priority: bool,
}

/// Returns `true` when `repo` represents Switchboard at the centre of the galaxy.
#[must_use]
pub fn is_galaxy_centre(repo: &str) -> bool {
    let short = repo.rsplit('/').next().unwrap_or(repo).trim();
    short.eq_ignore_ascii_case("switchboard")
        || short.eq_ignore_ascii_case("switchboard-universal")
}

/// Computes radial galaxy orbits (`0.0 ..= 1.0`) from `priority_copy` and `known_repos`.
///
/// - Validates all repository slugs and rejects case-insensitive duplicates inside
///   either input list.
/// - Places Switchboard at `distance_from_centre = 0.0` ([`GalaxyRing::CoreCentre`]).
/// - Places priority-ranked non-centre projects at strictly increasing distances across
///   [`GalaxyRing::InnerCore`] and [`GalaxyRing::MidDisc`].
/// - Places unlisted known repositories in [`GalaxyRing::OuterRim`] in deterministic
///   sorted order.
pub fn compute_galaxy_orbits(
    priority_copy: Option<&PriorityCopy>,
    known_repos: &[String],
    now: UnixSeconds,
) -> Result<GalaxyLayoutReport, CoreError> {
    let priority_order: &[String] = priority_copy.map_or(&[], |c| c.order.as_slice());
    priority::check_order(priority_order)?;

    let mut seen_priority_lower = BTreeSet::new();
    for repo in priority_order {
        validate_repo_slug(repo)?;
        if !seen_priority_lower.insert(repo.to_ascii_lowercase()) {
            return Err(CoreError::Refused(format!(
                "repos: `{repo}` is listed twice (case-insensitive)"
            )));
        }
    }

    let mut seen_known_lower = BTreeSet::new();
    let mut extra_repos = Vec::new();
    let mut centre_from_known: Option<String> = None;
    for repo in known_repos {
        validate_repo_slug(repo)?;
        let lower = repo.to_ascii_lowercase();
        if !seen_known_lower.insert(lower.clone()) {
            return Err(CoreError::Refused(format!(
                "known_repos: `{repo}` is listed twice"
            )));
        }
        if !seen_priority_lower.contains(&lower) {
            if is_galaxy_centre(repo) && centre_from_known.is_none() {
                centre_from_known = Some(repo.clone());
            } else {
                extra_repos.push(repo.clone());
            }
        }
    }
    extra_repos.sort();

    let mut orbits = Vec::new();
    let mut non_centre_priority: Vec<(usize, String)> = Vec::new();
    let mut centre_placed = false;

    for (rank, repo) in priority_order.iter().enumerate() {
        if !centre_placed && is_galaxy_centre(repo) {
            orbits.push(GalaxyOrbit {
                repo: repo.clone(),
                priority_rank: Some(rank),
                ring: GalaxyRing::CoreCentre,
                distance_from_centre: 0.0,
                angle_rad: 0.0,
                scale: 1.25,
                is_centre: true,
            });
            centre_placed = true;
        } else {
            non_centre_priority.push((rank, repo.clone()));
        }
    }

    if !centre_placed {
        if let Some(centre_repo) = centre_from_known {
            orbits.push(GalaxyOrbit {
                repo: centre_repo,
                priority_rank: None,
                ring: GalaxyRing::CoreCentre,
                distance_from_centre: 0.0,
                angle_rad: 0.0,
                scale: 1.25,
                is_centre: true,
            });
        }
    }

    let mid_total = non_centre_priority.len().saturating_sub(3);
    for (idx, (rank, repo)) in non_centre_priority.into_iter().enumerate() {
        let angle_rad = ((idx + 1) as f64 * GALAXY_GOLDEN_ANGLE_RAD) % std::f64::consts::TAU;
        let (ring, distance, scale) = if idx < 3 {
            let dist = 0.12 + 0.08 * (idx as f64);
            (GalaxyRing::InnerCore, dist, 1.0 - 0.05 * (idx as f64))
        } else {
            let mid_idx = idx - 3;
            let frac = if mid_total <= 1 {
                0.0
            } else {
                mid_idx as f64 / (mid_total - 1) as f64
            };
            let dist = 0.38 + 0.40 * frac;
            let sc = 0.82 - 0.27 * frac;
            (GalaxyRing::MidDisc, dist, sc)
        };
        orbits.push(GalaxyOrbit {
            repo,
            priority_rank: Some(rank),
            ring,
            distance_from_centre: distance,
            angle_rad,
            scale,
            is_centre: false,
        });
    }

    let outer_total = extra_repos.len();
    let base_angle_idx = orbits.len();
    for (idx, repo) in extra_repos.iter().enumerate() {
        let frac = if outer_total <= 1 {
            0.0
        } else {
            idx as f64 / (outer_total - 1) as f64
        };
        let distance = 0.84 + 0.14 * frac;
        let scale = 0.45 - 0.10 * frac;
        let angle_rad =
            ((base_angle_idx + idx + 1) as f64 * GALAXY_GOLDEN_ANGLE_RAD) % std::f64::consts::TAU;
        orbits.push(GalaxyOrbit {
            repo: repo.clone(),
            priority_rank: None,
            ring: GalaxyRing::OuterRim,
            distance_from_centre: distance,
            angle_rad,
            scale,
            is_centre: false,
        });
    }

    let priority_age_days = priority_copy.map(|c| priority::age_days(c, now));
    let stale_priority = priority_copy.is_some_and(|c| priority::is_stale(c, now));

    Ok(GalaxyLayoutReport {
        orbits,
        unlisted_repos: extra_repos,
        priority_age_days,
        stale_priority,
    })
}
