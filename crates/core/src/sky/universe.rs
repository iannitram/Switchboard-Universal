//! SKY-1, SKY-2 (`#333`): codifies what and where a project is in the Sky universe
//! by mapping each project's development stage to a deterministic celestial body.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::github::RepoSnapshot;
use crate::sky::features::{self, FeatureBlock, Release};
use crate::sky::layout;
use crate::CoreError;

/// Lifecycle development stage of a watched project in the Sky universe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CelestialStage {
    Proposal,
    Grilling,
    Spec,
    Roadmap,
    DevLoop,
    Release1,
    Post1,
    Parked,
    Archived,
}

impl CelestialStage {
    /// Canonical lowercase hyphenated stage identifier.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposal => "proposal",
            Self::Grilling => "grilling",
            Self::Spec => "spec",
            Self::Roadmap => "roadmap",
            Self::DevLoop => "dev-loop",
            Self::Release1 => "release-1.0",
            Self::Post1 => "post-1.0",
            Self::Parked => "parked",
            Self::Archived => "archived",
        }
    }
}

/// Visual celestial body rendered in the 3D/SVG Sky view for a [`CelestialStage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CelestialBody {
    GasCloud,
    CondensingNebula,
    Protostar,
    ProtoplanetaryDisk,
    MainSequenceSystem,
    LitStarCluster,
    ExpandingSupergiant,
    DormantAsteroid,
    RemnantDwarf,
}

impl CelestialBody {
    /// Deterministic celestial body corresponding to `stage`.
    #[must_use]
    pub fn for_stage(stage: CelestialStage) -> Self {
        match stage {
            CelestialStage::Proposal => Self::GasCloud,
            CelestialStage::Grilling => Self::CondensingNebula,
            CelestialStage::Spec => Self::Protostar,
            CelestialStage::Roadmap => Self::ProtoplanetaryDisk,
            CelestialStage::DevLoop => Self::MainSequenceSystem,
            CelestialStage::Release1 => Self::LitStarCluster,
            CelestialStage::Post1 => Self::ExpandingSupergiant,
            CelestialStage::Parked => Self::DormantAsteroid,
            CelestialStage::Archived => Self::RemnantDwarf,
        }
    }

    /// Canonical snake_case identifier for rendering and CLI output.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GasCloud => "gas_cloud",
            Self::CondensingNebula => "condensing_nebula",
            Self::Protostar => "protostar",
            Self::ProtoplanetaryDisk => "protoplanetary_disk",
            Self::MainSequenceSystem => "main_sequence_system",
            Self::LitStarCluster => "lit_star_cluster",
            Self::ExpandingSupergiant => "expanding_supergiant",
            Self::DormantAsteroid => "dormant_asteroid",
            Self::RemnantDwarf => "remnant_dwarf",
        }
    }
}

/// Computed celestial classification and visual metrics for one repository snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectCelestialClassification {
    pub repo: String,
    pub stage: CelestialStage,
    pub body: CelestialBody,
    pub brightness: f64,
    pub ambient_glow: f64,
    pub open_stars: usize,
    pub closed_stars: usize,
    pub feature_count: usize,
    pub explicit_stage: bool,
}

pub(crate) fn validate_repo_slug(repo: &str) -> Result<(), CoreError> {
    if repo.is_empty() || repo != repo.trim() {
        let msg = format!("invalid repository identifier `{repo}`: must be trimmed owner/name");
        return Err(CoreError::Refused(msg));
    }
    let Some((owner, name)) = repo.split_once('/') else {
        let msg = format!("invalid repository identifier `{repo}`: expected owner/name");
        return Err(CoreError::Refused(msg));
    };
    let ascii_ok = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
    let valid_seg = |s: &str| {
        !s.is_empty() && s != "." && s != ".." && !s.contains('/') && s.bytes().all(ascii_ok)
    };
    if !valid_seg(owner) || !valid_seg(name) {
        let msg = format!(
            "invalid repository identifier `{repo}`: owner and name must be safe ASCII slugs"
        );
        return Err(CoreError::Refused(msg));
    }
    Ok(())
}

fn parse_explicit_stage(roadmap_md: &str) -> Option<CelestialStage> {
    let punct = ['`', '*', '.', ',', ';'];
    for raw_line in roadmap_md.lines() {
        let lower = raw_line.trim().to_ascii_lowercase();
        let after = match lower.strip_prefix("stage:") {
            Some(rest) => rest,
            None => match lower.strip_prefix("current stage:") {
                Some(rest) => rest,
                None => continue,
            },
        };
        let token = after.trim().trim_matches(|c: char| punct.contains(&c));
        let matched = match token {
            "proposal" => Some(CelestialStage::Proposal),
            "grilling" => Some(CelestialStage::Grilling),
            "spec" | "specification" => Some(CelestialStage::Spec),
            "roadmap" => Some(CelestialStage::Roadmap),
            "dev-loop" | "dev loop" | "dev_loop" => Some(CelestialStage::DevLoop),
            "release-1.0" | "1.0" | "release 1.0" => Some(CelestialStage::Release1),
            "post-1.0" | "after-1.0" | "post 1.0" => Some(CelestialStage::Post1),
            "parked" => Some(CelestialStage::Parked),
            "archived" => Some(CelestialStage::Archived),
            _ => None,
        };
        if matched.is_some() {
            return matched;
        }
    }
    None
}

fn ambient_glow_for(stage: CelestialStage, brightness: f64) -> f64 {
    let b = brightness.clamp(0.0, 1.0);
    match stage {
        CelestialStage::Archived => 0.08,
        CelestialStage::Parked => 0.12,
        CelestialStage::Proposal => 0.15,
        CelestialStage::Grilling => 0.22,
        CelestialStage::Spec => 0.28,
        CelestialStage::Roadmap => 0.34,
        CelestialStage::DevLoop => (0.38 + 0.52 * b).clamp(0.38, 0.90),
        CelestialStage::Release1 => 1.0,
        CelestialStage::Post1 => (0.85 + 0.15 * b).clamp(0.85, 1.0),
    }
}

/// Classifies one [`RepoSnapshot`] into its [`CelestialStage`] and [`CelestialBody`].
///
/// Archived repositories always classify as [`CelestialStage::Archived`]
/// ([`CelestialBody::RemnantDwarf`]) regardless of stale roadmap text.
pub fn classify_project_celestial_body(
    snapshot: &RepoSnapshot,
) -> Result<ProjectCelestialClassification, CoreError> {
    validate_repo_slug(&snapshot.repo)?;

    let roadmap_text = snapshot.roadmap_md.as_deref().unwrap_or("");
    let block = if roadmap_text.trim().is_empty() {
        FeatureBlock {
            updated: None,
            features: Vec::new(),
        }
    } else {
        features::parse(roadmap_text)?
    };

    let open_stars = snapshot
        .issues
        .iter()
        .filter(|i| i.state.eq_ignore_ascii_case("open"))
        .count();
    let closed_stars = snapshot
        .issues
        .iter()
        .filter(|i| i.state.eq_ignore_ascii_case("closed"))
        .count();
    let brightness = layout::brightness(&snapshot.issues, &block);

    let (stage, explicit_stage) = if snapshot.archived {
        (CelestialStage::Archived, false)
    } else if let Some(explicit) = parse_explicit_stage(roadmap_text) {
        (explicit, true)
    } else if roadmap_text.trim().is_empty() && snapshot.issues.is_empty() {
        (CelestialStage::Proposal, false)
    } else if block.features.is_empty() {
        (CelestialStage::Roadmap, false)
    } else {
        let v1_issues: Vec<_> = snapshot
            .issues
            .iter()
            .filter(|i| i.milestone.as_deref() == Some("1.0"))
            .collect();
        let v1_open = v1_issues
            .iter()
            .filter(|i| i.state.eq_ignore_ascii_case("open"))
            .count();
        let dark_v1 = block
            .features
            .iter()
            .filter(|f| f.release == Release::V1)
            .filter(|f| {
                let label = format!("feature:{}", f.id);
                !snapshot.issues.iter().any(|i| i.labels.contains(&label))
            })
            .count();

        if !v1_issues.is_empty() && v1_open == 0 && dark_v1 == 0 {
            let has_after = block
                .features
                .iter()
                .any(|f| matches!(f.release, Release::After1 | Release::After2));
            if has_after && open_stars > 0 {
                (CelestialStage::Post1, false)
            } else {
                (CelestialStage::Release1, false)
            }
        } else {
            (CelestialStage::DevLoop, false)
        }
    };

    let body = CelestialBody::for_stage(stage);
    let ambient_glow = ambient_glow_for(stage, brightness);

    Ok(ProjectCelestialClassification {
        repo: snapshot.repo.clone(),
        stage,
        body,
        brightness,
        ambient_glow,
        open_stars,
        closed_stars,
        feature_count: block.features.len(),
        explicit_stage,
    })
}

/// Classifies a set of repository snapshots in deterministic repository order,
/// refusing duplicate repositories.
pub fn classify_universe(
    snapshots: &[RepoSnapshot],
) -> Result<Vec<ProjectCelestialClassification>, CoreError> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(snapshots.len());
    for snap in snapshots {
        validate_repo_slug(&snap.repo)?;
        if !seen.insert(snap.repo.to_ascii_lowercase()) {
            let msg = format!(
                "duplicate repository `{}` in universe classification",
                snap.repo
            );
            return Err(CoreError::Refused(msg));
        }
        out.push(classify_project_celestial_body(snap)?);
    }
    out.sort_by(|a, b| a.repo.cmp(&b.repo));
    Ok(out)
}
