//! Switchboard core: the one library every face (the GUI, the `switchboard` CLI and
//! `switchboard mcp`) calls. The core owns every rule; faces hold none of their own.
//!
//! Each module's header says what it owns, with its Musts (SPEC.md) where it has any. The code
//! map (`docs/code-map.md`) gives each source file one line with its status, and an issue that
//! fills a module moves it from planned to present.

// No stub is left. The allow stays for the functions that have no caller yet (ROADMAP.md,
// unspecified:); take it out when clippy passes without it.
#![allow(unused_variables, dead_code)]

pub mod abilities;
pub mod autopilot;
pub mod backup;
pub mod backup_run;
pub mod budget;
pub mod budget_quota;
pub mod bug;
pub mod caldav;
pub mod caldav_sync;
pub mod clock;
pub mod confirm;
pub mod dashboard;
pub mod error;
pub mod faces;
pub mod fleet;
pub mod fleet_errors;
pub mod fleet_native;
pub mod frontdoor;
pub mod gamification;
pub mod gamification_ledger;
pub mod github;
pub mod guarded;
pub mod it;
pub mod it_triage;
pub mod it_waiting;
pub mod joblog;
pub mod line_file;
pub mod loadouts;
pub mod loadouts_sync;
pub mod lock;
pub mod parity;
pub mod platform;
pub mod platforms_ext;
pub mod platforms_gamemode;
pub mod platforms_service;
pub mod plugins;
pub mod read;
pub mod relay;
pub mod relay_outbox;
pub mod relay_sync;
pub mod renumber;
pub mod reports;
pub mod reports_rollup;
pub mod roadmap;
pub mod rules;
pub mod runner;
pub mod settings;
pub mod sky;
pub mod state_file;
pub mod unit;
pub mod waiting;
pub mod workloop;

pub use error::{CoreError, ErrorBody, ErrorCode};
