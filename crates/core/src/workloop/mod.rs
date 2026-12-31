//! `workloop`: unattended per-star build loop (`docs/work-loop.md`, `local-only`, after 1.0).
//!
//! Runs stars in dependency order where every builder turn starts with a fresh-context catch-up
//! packet built by code to the probed model window. The harness—never the builder—runs every
//! locked check, records three-valued results (`Good`, `Passed`, `NotGood`, `Unverified`), checks
//! `files_allowed`, writes the handoff from objective facts, and enforces the stall guard and
//! persisted caps.
//!
//! No module under `workloop/` spawns raw shell processes directly; builder turns and check runs
//! execute through caller-supplied traits (`TurnExecutor`, `CheckRunner`, `BudgetGate`,
//! `TurnRouter`) backed by `FleetBridge`.

pub mod backlog;
pub mod handoff;
pub mod judge;
pub mod outer;
pub mod packet;
pub mod prep;
pub mod progress;
pub mod queue;
pub mod readiness;
pub mod run;
pub mod sky_readiness;
pub mod symbols;
pub mod trim;
pub mod wall_clock;

use serde::{Deserialize, Serialize};

pub use backlog::{next_per_repo, plan_backlog, BacklogPlan, ReadinessGap};
pub use handoff::{build_handoff, DiffStat, HandoffInput, HandoffRecord, HandoffStore};
pub use judge::{
    check_file_fence, judge_round, CheckExecution, CheckOutcome, CheckRunner, CheckValue,
    FenceViolation, RoundJudgment,
};
pub use outer::{
    classify_outcome_tag, run_outer_backlog, run_replay_bench, BacklogRunReport, ReplayCaseResult,
    ReplayCheckScript, ReplayFixture, ReplayTurnScript,
};
pub use packet::{
    build_catch_up_packet, extract_code_map_snippet, CatchUpPacket, PacketError, PacketInputs,
    CHARS_PER_TOKEN, DEFAULT_WINDOW_SHARE_DEN, DEFAULT_WINDOW_SHARE_NUM,
};
pub use progress::{hash_worktree, ProgressVerdict, StallGuard, StallState, MAX_UNCHANGED_TURNS};
pub use queue::{
    order_by_prefix, plan_overnight_shift, shared_prefix_bytes, star_prefix_key,
    OvernightShiftWindow, ShiftSchedule,
};
pub use readiness::{
    compile_brief, evaluate_readiness, max_brief_bytes_for_size, propose_ghost_splits,
    GhostSplitStar, ReadinessLevel, ReadinessReport, EASY_MAX_BRIEF_BYTES, HARD_MAX_BRIEF_BYTES,
    LOCAL_MAX_FILES_ALLOWED, MEDIUM_MAX_BRIEF_BYTES,
};
pub use run::{
    BudgetGate, ModelPick, ParkReason, StarDriver, StarOutcome, StarRunState, TurnExecutor,
    TurnResult, TurnRouter, WorkloopCaps,
};
pub use symbols::{
    check_symbol_fence, extract_exported_symbols, ExportedSymbol, SymbolFence, SymbolViolation,
    SymbolViolationKind,
};
pub use trim::{
    cap_command_output_tail, cap_file_read, cap_head_utf8, cap_tail_utf8, cap_tool_result,
    effective_context_budget, parse_overflow_limit_tokens, trim_transcript_to_budget,
    TranscriptEntry, TranscriptKind, TrimmedTranscript, DEFAULT_CLOUD_BUDGET_TOKENS,
    DEFAULT_LOCAL_BUDGET_TOKENS, KEEP_RECENT_MESSAGES, MAX_COMMAND_TAIL_BYTES, MAX_FILE_READ_BYTES,
    MAX_TOOL_RESULT_BYTES, OLD_TOOL_RESULT_MAX_CHARS,
};
pub use wall_clock::{
    assess_unverified_merge_gate, clock_budget_for_size, evaluate_turn_clock, TurnClockBudget,
    TurnClockPolicy, TurnClockVerdict, UnverifiedMergeAssessment, EASY_QUIET_SECS, EASY_WALL_SECS,
    HARD_QUIET_SECS, HARD_WALL_SECS, MEDIUM_QUIET_SECS, MEDIUM_WALL_SECS,
};

/// A single locked verification check defined for a star before the build starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedCheck {
    pub name: String,
    pub command: String,
    pub required_for_good: bool,
}

/// Full specification of one star entering the work loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarSpec {
    pub repo: String,
    pub issue: u64,
    pub node_id: Option<String>,
    pub title: String,
    pub size: String,
    pub brief: String,
    pub files_allowed: Vec<String>,
    pub locked_test_files: Vec<String>,
    pub code_map_modules: Vec<String>,
    pub checks: Vec<LockedCheck>,
}

impl StarSpec {
    /// Canonical identifier in `<repo>#<issue>` form.
    pub fn star_id(&self) -> String {
        format!("{}#{}", self.repo, self.issue)
    }
}
