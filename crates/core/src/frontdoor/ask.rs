//! #384: the front door as one call, for every face. The Chat view's Send, the CLI's `ask` and
//! MCP's `ask` all route and answer here (FD-1, FD-11); "Send as a fleet job" (FD-12) is
//! `send_as_job`. A dry run routes and stops: nothing is sent, stored or spent.
//!
//! FD-4: when an ask needs the router, `ask_on` reads the ledger's and the chat threads' rows
//! once and the router picks by them (`router::route_with_rows`). An open chat that stays on its
//! model asks no router, so its follow-ups read none.
//!
//! The local Qwen fallback (FD-3) is applied in `ask_on` and nowhere else, so the window, the
//! CLI and MCP share it. On a dry run the CLI prints `Asked.budget_snapshot` as
//! `budget snapshot: stale (...)` and each `Asked.refresh_first` line as it is. `send_as_job` is
//! the call behind the window's `chat_send_as_job` and `ask_as_job` (CLI with `--thread`, MCP
//! with `thread`, for a chat). `infer_unmet` gives `ask_as_job` its needs when the caller names
//! none (CLI with no `--unmet`, MCP with no `unmet`).

use super::adapters::{ChatTransport, HttpChatTransport};
use super::answer::{self, AnswerContext, ChatReply};
use super::chat;
use super::label_costs;
use super::labeller::{LabelSpent, SmallLabeller};
use super::rating_log::rating_id;
use super::router;
use super::thread::{is_turn, ThreadStore};
use crate::abilities::{AbilitiesIndex, FleetModels};
use crate::clock::{Clock, SystemClock, UnixSeconds};
use crate::fleet::FleetBridge;
use crate::it::Loadout;
use crate::joblog::{self, JobRow, RowSource};
use crate::{reports, CoreError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What one ask came to: the Chat view's reply (the route, and the answer when one was made),
/// and whether it was a dry run (the route alone).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Asked {
    #[serde(flatten)]
    pub reply: ChatReply,
    pub dry_run: bool,
    /// #430: on a dry run whose budget snapshot holds a stale reading, how old:
    /// `stale (<pool> <age> min old, ...)` (`chat::SnapshotGate::stale_line`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_snapshot: Option<String>,
    /// #433: on a dry run, one line per stale auto-read pool the route asked about, which a real
    /// ask would refresh before trusting (`chat::SnapshotGate::refresh_lines`): `a real ask would
    /// refresh <pool> first; this answer uses the reading from <N> min ago`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refresh_first: Vec<String>,
}

/// What an ask reads from outside the core; `ask` passes the real ones.
pub struct Seams<'a> {
    /// This machine's fleet name (`FleetModels::local_machine`); None: no local model.
    pub machine: Option<&'a str>,
    /// FD-2's small labeller, asked only when the rules name no kind.
    pub small: Option<&'a dyn SmallLabeller>,
    /// The value of an environment variable, by name.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// Makes a transport for one call.
    pub transport: &'a dyn Fn() -> Box<dyn ChatTransport>,
    /// FD-3 (#377): whether the local Qwen server answers now, asked with the fleet config's
    /// `qwen_server_url` for this machine.
    pub qwen_up: &'a dyn Fn(&str) -> bool,
}

/// AUTO-1: whether the outgoing model's pool may spend on a move's summary
/// (`AnswerContext::may_spend`): `fleet budget allow <service>`. A gate that fails is a no, so
/// nothing is spent unasked, and stderr gets one line saying so; the move goes on.
fn summary_allowed(fleet: &FleetBridge, service: &str) -> bool {
    crate::autopilot::may_spend(fleet, service).unwrap_or_else(|e| {
        eprintln!("switchboard: {service} was not asked for this chat's summary: {e}");
        false
    })
}

/// FD-4: a thread's rows with each thumbs row given the cost of the answer it rates, found by
/// `rating_log::rating_id`. A stored thumbs row has no cost of its own, and the router takes the
/// cheapest model by the cost on the rated rows.
fn with_answer_costs((handoff_id, mut rows): (String, Vec<JobRow>)) -> Vec<JobRow> {
    let costs: HashMap<String, f64> = (0..)
        .zip(rows.iter().filter(|row| is_turn(row)))
        .filter_map(|(turn, row)| Some((rating_id(&handoff_id, turn), row.cost_usd?)))
        .collect();
    for row in &mut rows {
        if row.rating.is_some() && row.cost_usd.is_none() {
            row.cost_usd = row.id.as_ref().and_then(|id| costs.get(id)).copied();
        }
    }
    rows
}

/// FD-4: the rows the router picks by: the ledger's, then every chat thread's, each thumbs row
/// with its answer's cost (`with_answer_costs`). A ledger that
/// cannot be read gives no ledger rows and a thread that cannot be read is skipped, so this
/// never fails an ask.
fn routing_rows(
    fleet: &FleetBridge,
    data_dir: &Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<JobRow> {
    let named = env(reports::FLEET_STATE_DIR_ENV).map(OsString::from);
    let state = reports::state_dir(fleet.root(), named.as_deref());
    let events = joblog::read_ledger(&joblog::ledger_files(fleet.root(), &state));
    let chat: Vec<JobRow> = reports::thread_rows(data_dir)
        .into_iter()
        .flat_map(with_answer_costs)
        .collect();
    joblog::read_all(&events.unwrap_or_default(), &chat)
}

/// FD-2, FD-11: the row of a paid labeller call on `thread`: what it spent, and no kind, text
/// or outcome, so it is no turn and the router does not count it.
fn label_row(spent: &LabelSpent, thread: &str) -> JobRow {
    JobRow {
        role: Some(answer::LABELLER_ROLE.to_string()),
        lane: Some(spent.service.clone()),
        model: Some(spent.model.clone()),
        tokens_in: spent.tokens_in,
        tokens_out: spent.tokens_out,
        tokens: spent
            .tokens_in
            .zip(spent.tokens_out)
            .map(|(tokens_in, tokens_out)| tokens_in.saturating_add(tokens_out)),
        cost_usd: spent.cost_usd,
        handoff_id: Some(thread.to_string()),
        source: RowSource::Chat,
        ..JobRow::default()
    }
}

/// FD-2, FD-11: log a paid labeller call on `thread` when one exists, or in
/// `<data>/labelling-costs.jsonl` when the ask ended with no chat thread.
pub fn tally_label(
    data_dir: &Path,
    spent: &LabelSpent,
    thread: Option<&str>,
    now: UnixSeconds,
) -> Result<(), CoreError> {
    match thread {
        Some(id) => ThreadStore::new(data_dir).append(id, &label_row(spent, id)),
        None => label_costs::record(data_dir, spent, now),
    }
}

fn real_reply(
    fleet: &FleetBridge,
    data_dir: &Path,
    message: &str,
    handoff_id: Option<&str>,
    seams: &Seams,
) -> Result<ChatReply, CoreError> {
    let router = |message: &str, index: &_, gate: &dyn router::BudgetGate, complexity| {
        let rows = routing_rows(fleet, data_dir, seams.env);
        router::route_with_rows(message, index, gate, complexity, seams.small, &rows)
    };
    let complexity = chat::estimate_complexity(message);
    let route = chat::route_in_thread_on(
        fleet,
        seams.machine,
        data_dir,
        handoff_id,
        message,
        complexity,
        router,
    )?;
    let fallback = chat::qwen_fallback_on(fleet, seams.machine, &route, seams.qwen_up)?;
    let qwen = answer::qwen_base_url(fleet, seams.machine);
    let qwen_model = answer::qwen_model(fleet, seams.machine);
    let ctx = AnswerContext {
        data_dir,
        qwen_base_url: qwen.as_deref(),
        qwen_model: qwen_model.as_deref(),
        env: seams.env,
        transport: seams.transport,
        may_spend: &|service| summary_allowed(fleet, service),
    };
    match fallback {
        Some(fallback) => answer::answer_fallback(fallback, message, handoff_id, &ctx),
        None => answer::answer_route(route, message, handoff_id, &ctx),
    }
}

/// `ask` over its seams. The route is `chat::route_in_thread_on` with the real router; a wait
/// for budget then falls back to the local Qwen lane when it is up (`chat::qwen_fallback_on`,
/// FD-3). Unless `dry_run`, `answer` then answers it and stores the turn; a dry run's reply is
/// the route (and the fallback's reason) alone.
///
/// #430: a dry run never asks `fleet budget allow` (which may refresh a stale paid pool's
/// reading) and writes nothing: it routes over the budget snapshot on disk
/// (`chat::SnapshotGate`) and says how old the snapshot is when a reading in it is stale.
/// #433: it says which stale auto-read pool a real ask would refresh first, and lets the
/// local Qwen lane through as `fleet budget allow qwen` does.
pub fn ask_on(
    fleet: &FleetBridge,
    data_dir: &Path,
    message: &str,
    handoff_id: Option<&str>,
    dry_run: bool,
    seams: &Seams,
) -> Result<Asked, CoreError> {
    // Asked at most once, and not for an open chat that stays on its model or moves back to it.
    let router = |message: &str, index: &_, gate: &dyn router::BudgetGate, complexity| {
        let rows = routing_rows(fleet, data_dir, seams.env);
        router::route_with_rows(message, index, gate, complexity, seams.small, &rows)
    };
    let complexity = chat::estimate_complexity(message);
    if dry_run {
        let snapshot = chat::SnapshotGate::read(fleet)?;
        let route = chat::route_in_thread_gated(
            fleet,
            seams.machine,
            data_dir,
            handoff_id,
            message,
            complexity,
            &snapshot,
            router,
        )?;
        let fallback =
            chat::qwen_fallback_gated(fleet, seams.machine, &route, &snapshot, seams.qwen_up)?;
        let reply = match fallback {
            Some(fallback) => ChatReply {
                fallback: Some(fallback.reason),
                ..answer::route_alone(fallback.route)
            },
            None => answer::route_alone(route),
        };
        return Ok(Asked {
            reply,
            dry_run,
            budget_snapshot: snapshot.stale_line(),
            refresh_first: snapshot.refresh_lines(),
        });
    }
    let result = real_reply(fleet, data_dir, message, handoff_id, seams);
    if let Some(spent) = seams.small.and_then(|small| small.take_spent()) {
        let thread = result
            .as_ref()
            .ok()
            .and_then(|reply| reply.handoff_id.as_deref());
        if let Err(e) = tally_label(data_dir, &spent, thread, SystemClock.now()) {
            eprintln!("switchboard: the labeller's call was not logged: {e}");
        }
    }
    let reply = result?;
    Ok(Asked {
        reply,
        dry_run,
        budget_snapshot: None,
        refresh_first: Vec::new(),
    })
}

/// FD-1, FD-11: route one message in thread `handoff_id` (None starts one) and answer it, as
/// the Chat composer's Send does: this machine's name, the live labeller, the process
/// environment for the keys and the real HTTP transport. With `dry_run` it routes and stops:
/// no model is sent the message, no thread is written and nothing is spent (the labeller, a
/// local model, may still be asked for the kind; the paid labeller fallback is disabled).
pub fn ask(
    fleet: &FleetBridge,
    data_dir: &Path,
    message: &str,
    handoff_id: Option<&str>,
    dry_run: bool,
) -> Result<Asked, CoreError> {
    let machine = FleetModels::local_machine();
    let local = if dry_run {
        chat::local_labeller(fleet, machine.as_deref())
    } else {
        None
    };
    let live = if dry_run {
        None
    } else {
        chat::live_labeller(fleet, machine.as_deref())
    };
    let small: Option<&dyn SmallLabeller> = if dry_run {
        local.as_ref().map(|s| s as &dyn SmallLabeller)
    } else {
        live.as_ref().map(|s| s as &dyn SmallLabeller)
    };
    let env = |name: &str| std::env::var(name).ok();
    let transport = || -> Box<dyn ChatTransport> { Box::new(HttpChatTransport::new()) };
    let seams = Seams {
        machine: machine.as_deref(),
        small,
        env: &env,
        transport: &transport,
        qwen_up: &crate::autopilot::passes::http_qwen_probe,
    };
    ask_on(fleet, data_dir, message, handoff_id, dry_run, &seams)
}

/// A caller with no window names a thread by hand, so the thread must be there: one that has
/// no stored row is refused (the window only names threads it opened).
pub fn known_thread(data_dir: &Path, handoff_id: &str) -> Result<(), CoreError> {
    if ThreadStore::new(data_dir).exists(handoff_id)? {
        Ok(())
    } else {
        Err(CoreError::Refused(format!("no thread {handoff_id}")))
    }
}

/// `ask` for the CLI and MCP: a named thread must exist (`known_thread`).
pub fn ask_headless(
    fleet: &FleetBridge,
    data_dir: &Path,
    message: &str,
    handoff_id: Option<&str>,
    dry_run: bool,
) -> Result<Asked, CoreError> {
    if let Some(id) = handoff_id {
        known_thread(data_dir, id)?;
    }
    ask(fleet, data_dir, message, handoff_id, dry_run)
}

/// FD-12: send a held request as a fleet job another machine pulls (`it::send_held_job`), from
/// this machine: its name is `FLEET_MACHINE`, else the machine file under the home folder
/// (`it::this_machine`). With `thread` (the app data folder and the chat's handoff id) the job
/// carries the chat's packet and the move is stored (`answer::send_thread_as_job`, FD-6);
/// without one the request goes as it is.
pub fn send_as_job(
    fleet: &FleetBridge,
    kind: &str,
    request: &str,
    unmet: &[String],
    thread: Option<(&Path, &str)>,
) -> Result<serde_json::Value, CoreError> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let env_name = std::env::var("FLEET_MACHINE").ok();
    let machine = crate::it::this_machine(env_name.as_deref(), &home).unwrap_or_default();
    let mut send = |text: &str| crate::it::send_held_job(fleet, kind, text, unmet, &machine);
    let Some((data_dir, handoff_id)) = thread else {
        return send(request);
    };
    let qwen = answer::qwen_base_url(fleet, FleetModels::local_machine().as_deref());
    let qwen_model = answer::qwen_model(fleet, FleetModels::local_machine().as_deref());
    let env = |name: &str| std::env::var(name).ok();
    let transport = || -> Box<dyn ChatTransport> { Box::new(HttpChatTransport::new()) };
    let ctx = AnswerContext {
        data_dir,
        qwen_base_url: qwen.as_deref(),
        qwen_model: qwen_model.as_deref(),
        env: &env,
        transport: &transport,
        may_spend: &|service| summary_allowed(fleet, service),
    };
    answer::send_thread_as_job(handoff_id, kind, request, &job_why(unmet), &ctx, &mut send)
}

/// Why a chat sent as a fleet job moved, for its work-tree line.
pub fn job_why(unmet: &[String]) -> String {
    if unmet.is_empty() {
        "I sent it as a fleet job".to_string()
    } else {
        format!("I sent it as a fleet job (needs {})", unmet.join(", "))
    }
}

/// FD-12 (#429): a request this machine holds, which the Chat view offers to send as a fleet
/// job: its kind, the request text, and the needs this machine's loadout does not meet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub kind: String,
    pub request: String,
    pub unmet: Vec<String>,
}

/// FD-12 (#429, #433): the needs of request kind `kind` that `loadout` does not meet
/// (`it::unmet`). A kind the abilities index does not list as a request kind is refused.
pub fn unmet_needs(
    fleet: &FleetBridge,
    machine: Option<&str>,
    kind: &str,
    loadout: &Loadout,
) -> Result<Vec<String>, CoreError> {
    let index = AbilitiesIndex::load_with(fleet, machine)?;
    let ability = index
        .get(kind)
        .filter(|ability| ability.request)
        .ok_or_else(|| CoreError::Refused(format!("no request kind {kind}")))?;
    Ok(crate::it::unmet(&ability.needs, loadout))
}

/// FD-12 (#429): the request the Chat view holds for `reply`: its kind and the message, with
/// the needs `loadout` (this machine's, as last read) does not meet. None when the loadout has
/// not been read, the route names no kind or not a request kind, or every need is met.
pub fn held_request(
    fleet: &FleetBridge,
    machine: Option<&str>,
    reply: &ChatReply,
    message: &str,
    loadout: Option<&Loadout>,
) -> Option<Held> {
    let loadout = loadout?;
    let kind = reply.route.kind.as_deref()?;
    let unmet = unmet_needs(fleet, machine, kind, loadout).ok()?;
    (!unmet.is_empty()).then(|| Held {
        kind: kind.to_string(),
        request: message.to_string(),
        unmet,
    })
}

/// FD-12 (#433): the unmet needs for `ask_as_job` when the caller names none: request kind
/// `kind`'s needs against this machine's loadout, read now (`it::read_this_machine`). A kind
/// whose needs this machine meets is refused: there is nothing to hold.
pub fn infer_unmet(
    fleet: &FleetBridge,
    kind: &str,
    loadout: &Loadout,
) -> Result<Vec<String>, CoreError> {
    let unmet = unmet_needs(
        fleet,
        FleetModels::local_machine().as_deref(),
        kind,
        loadout,
    )?;
    if unmet.is_empty() {
        return Err(CoreError::Refused(format!(
            "this machine meets every need of {kind}: nothing to send as a job"
        )));
    }
    Ok(unmet)
}
