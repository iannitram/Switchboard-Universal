//! `switchboard mcp`: JSON-RPC over stdio.
//! MCP-1: without a role flag, six read tools only: `sky`, `constellation`, `star`, `waiting`,
//! `reports`, `budget`, their schemas under about 2,000 tokens together.
//! MCP-2: with a role flag, that role's write tools, each through CORE-3: project-manager
//! `merge`, `request_archive`, `request_restore`, `drop_request` (#347: these file or turn down
//! a Waiting on you request and can never confirm one). These four go through
//! `switchboard_core::guarded` with `CoreWrites` as the adapter: the rules are there, and here are
//! only MCP's wording and reply shape. A refused one gives the Error code of the core's error
//! (`setting_missing` for an unset data folder, `not_found` for a repo it does not know); a
//! `merge` failure is always `refused` or `in_job_worktree`.
//! Budget-manager holds `set_pool_cap`, `pool_edit` (plan, cap, reset, cost, #374) and
//! `budget_refresh` (#374), the pool edits through `rules::guard_pool_edit` and
//! `budget::save_pool_edit`, as the CLI's commands of the same names.
//! `reports` takes the CLI's `project`, `outcome` and `pool` filters (#358).
//! #384: project-manager also holds the front door, `ask`, `ask_as_job` and `rate`
//! (`mcp_frontdoor.rs`), through `rules::guard_front_door`.
//! MCP-3: inside a job worktree, no write tool whatever the flag.
//! #375: the satellite role also reads `errors`, the fleet errors the app recorded and the open
//! IT tickets (IT-3: triage runs on another machine). MCP-1's six stay the list with no role.
//! A line that is not UTF-8, a batch or any other non-object gets a JSON-RPC error.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{json, Value};
use switchboard_core::budget::{self, PoolEdit};
use switchboard_core::clock::{Clock, UnixSeconds};
use switchboard_core::confirm;
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::faces::{Effect, REGISTRY};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::guarded::{self, Asked, GuardedWrites};
use switchboard_core::read::Warning;
use switchboard_core::rules::{self, Caller, Face, GuardedAction, Role, Verdict};
use switchboard_core::waiting::Item;

#[path = "mcp_frontdoor.rs"]
pub mod frontdoor;

/// The core behind the tools. `serve` passes a read tool's name and arguments here and returns
/// the answer as text. The real core is a thin struct in main.rs.
pub trait ReadCore {
    fn call(&self, tool: &str, args: &Value) -> Result<Value, ErrorBody>;

    /// `call` with what the answer leaves out; the reply carries the warnings beside it.
    fn call_with_warnings(
        &self,
        tool: &str,
        args: &Value,
    ) -> Result<(Value, Vec<Warning>), ErrorBody> {
        self.call(tool, args).map(|answer| (answer, Vec::new()))
    }

    /// `call_with_warnings` with a note: a JSON object of facts about the read, or `None`; the
    /// reply carries it as its last content block.
    fn call_with_notes(
        &self,
        tool: &str,
        args: &Value,
    ) -> Result<(Value, Vec<Warning>, Option<Value>), ErrorBody> {
        self.call_with_warnings(tool, args)
            .map(|(answer, warnings)| (answer, warnings, None))
    }
}

/// The core behind the write tools (MCP-2): the guarded writes (`GuardedWrites`) and the rest.
/// The real one is `CoreWrites`.
pub trait WriteCore: GuardedWrites {
    /// BUD-2: save `edit` (file, ledger row and Waiting item, all or nothing, #340). `tool`
    /// names the tool in the text; `Ok` is the reply stating what was set (#362), `Err` the
    /// reason nothing changed.
    fn pool_edit(&self, tool: &str, edit: &PoolEdit) -> Result<String, String>;
    /// BUD-2: `pool_edit` with the cap alone.
    fn set_pool_cap(&self, pool: &str, cap: f64) -> Result<String, String> {
        let edit = PoolEdit {
            pool: pool.to_string(),
            cap: Some(cap),
            ..PoolEdit::default()
        };
        self.pool_edit("set_pool_cap", &edit)
    }
    /// BUD-3: re-read every pool that has a reader now (`fleet budget --refresh`); the rows.
    fn budget_refresh(&self) -> Result<Value, String>;
    /// #384: one front door call (`frontdoor::run` in the real core); the answer as JSON.
    fn front_door(&self, call: &frontdoor::Call) -> Result<Value, String> {
        Err(format!("{}: this core has no front door", call.tool()))
    }
    /// The time a filed request is stamped with.
    fn now(&self) -> UnixSeconds {
        0
    }
}

/// MCP-2: the real write core, and MCP's `GuardedWrites`. `merge` is the CLI's merge (CLI-3,
/// #242); `set_pool_cap` is BUD-2's `save_edit`; `file` adds a local Waiting on you item.
pub struct CoreWrites<'a> {
    pub merge: &'a dyn Fn(&str, u64) -> Result<(), String>,
    /// The pipeline checkout (`SWITCHBOARD_PIPELINE`); `None` when unset.
    pub fleet: Option<FleetBridge>,
    /// The app data folder (`SWITCHBOARD_DATA`, else the desktop app's); `None` when unknown.
    pub data: Option<PathBuf>,
    pub clock: &'a dyn Clock,
}

impl GuardedWrites for CoreWrites<'_> {
    /// Does not look at the data folder: the closure is the CLI's merge, which reads its own.
    fn merge(&self, repo: &str, pr: u64) -> Result<(), CoreError> {
        (self.merge)(repo, pr).map_err(CoreError::Refused)
    }

    fn file(&self, item: Item) -> Result<(), CoreError> {
        guarded::file(self.data_dir()?, item)
    }

    fn full_repo(&self, repo: &str) -> Result<Option<String>, CoreError> {
        guarded::full_repo(self.data_dir()?, repo)
    }

    fn drop_requests(
        &self,
        action: &GuardedAction,
        caller: &Caller,
    ) -> Result<Vec<String>, CoreError> {
        confirm::drop_requests_for(self.data_dir()?, action, caller).map(|dropped| dropped.lines)
    }
}

impl WriteCore for CoreWrites<'_> {
    fn pool_edit(&self, tool: &str, edit: &PoolEdit) -> Result<String, String> {
        let fleet = self
            .fleet
            .as_ref()
            .ok_or_else(|| format!("{tool}: set SWITCHBOARD_PIPELINE to your pipeline checkout"))?;
        let data = self
            .data
            .as_ref()
            .ok_or_else(|| format!("{tool}: set SWITCHBOARD_DATA to the app data folder"))?;
        let pool = &edit.pool;
        // An empty pool name leaves no gap before the colon (#416).
        let who = if pool.is_empty() {
            tool.to_string()
        } else {
            format!("{tool} {pool}")
        };
        let saved = budget::save_pool_edit(fleet, edit, data, self.clock)
            .map_err(|e| format!("{who}: {e}"))?;
        Ok(format!(
            "{tool} {pool}: {}",
            budget::edit_summary(&saved.ledger_row)
        ))
    }

    fn budget_refresh(&self) -> Result<Value, String> {
        let fleet = self.fleet.as_ref().ok_or_else(|| {
            "budget_refresh: set SWITCHBOARD_PIPELINE to your pipeline checkout".to_string()
        })?;
        let rows = budget::refresh(fleet).map_err(|e| format!("budget_refresh: {e}"))?;
        serde_json::to_value(rows).map_err(|e| format!("budget_refresh: {e}"))
    }

    fn front_door(&self, call: &frontdoor::Call) -> Result<Value, String> {
        frontdoor::run(call, self.fleet.as_ref(), self.data.as_deref())
    }

    fn now(&self) -> UnixSeconds {
        self.clock.now()
    }
}

impl CoreWrites<'_> {
    /// The app data folder, or the error that names it.
    fn data_dir(&self) -> Result<&std::path::Path, CoreError> {
        self.data
            .as_deref()
            .ok_or(CoreError::MissingPath(guarded::DATA_FOLDER))
    }
}

/// A `WriteCore` as the `GuardedWrites` the core takes: a `&dyn WriteCore` cannot be passed as
/// its supertrait before Rust 1.86.
struct Guarded<'a>(&'a dyn WriteCore);

impl GuardedWrites for Guarded<'_> {
    fn merge(&self, repo: &str, pr: u64) -> Result<(), CoreError> {
        self.0.merge(repo, pr)
    }

    fn file(&self, item: Item) -> Result<(), CoreError> {
        self.0.file(item)
    }

    fn full_repo(&self, repo: &str) -> Result<Option<String>, CoreError> {
        self.0.full_repo(repo)
    }

    fn drop_requests(
        &self,
        action: &GuardedAction,
        caller: &Caller,
    ) -> Result<Vec<String>, CoreError> {
        self.0.drop_requests(action, caller)
    }

    fn confirm_restore_new(
        &self,
        typed: &str,
        into: &str,
        caller: &Caller,
    ) -> Result<Vec<String>, CoreError> {
        self.0.confirm_restore_new(typed, into, caller)
    }
}

/// MCP-2: the write tools a role holds, in this order. No role, or a role with none, holds none.
/// #385: the autopilot's pass tools come last: `autopilot_pass` for the Project Manager,
/// `satellite_tick` for the satellite.
pub fn write_tools(role: &Role) -> Vec<&'static str> {
    REGISTRY
        .iter()
        .filter(|spec| {
            spec.mcp.is_some() && spec.mcp_roles.contains(role) && spec.effects != [Effect::Read]
        })
        .filter_map(|spec| spec.mcp)
        .collect()
}

/// #375: the read tools a role adds to MCP-1's six, in this order. The satellite is the machine
/// that triages IT tickets (IT-3), so it reads the fleet errors and the tickets.
pub fn role_read_tools(role: &Role) -> Vec<&'static str> {
    REGISTRY
        .iter()
        .filter(|spec| {
            spec.mcp.is_some() && spec.mcp_roles.contains(role) && spec.effects == [Effect::Read]
        })
        .filter_map(|spec| spec.mcp)
        .collect()
}

fn mcp_spec(name: &str) -> Option<&'static switchboard_core::faces::CommandSpec> {
    REGISTRY.iter().find(|spec| spec.mcp == Some(name))
}

fn may_call(spec: &switchboard_core::faces::CommandSpec, role: Option<&Role>) -> bool {
    match role {
        None => spec.listed_without_role(),
        Some(role) => {
            (spec.effects == [Effect::Read] && spec.mcp_roles.is_empty())
                || spec.mcp_roles.contains(role)
        }
    }
}

/// #385: the role an autopilot tool is guarded with (`rules::guard_autopilot`), or `None` for
/// any other tool. The status read is asked with the caller's own role, so only the job
/// worktree check can refuse it.
fn autopilot_needs(tool: &str, role: Option<&Role>) -> Option<Role> {
    match tool {
        "autopilot_pass" => Some(Role::ProjectManager),
        "satellite_tick" => Some(Role::Satellite),
        "autopilot_status" => role.cloned(),
        _ => None,
    }
}

/// A refusal as its error body: `in_job_worktree` only when the guard refused for that reason.
fn refusal_body(text: String) -> ErrorBody {
    let code = if rules::is_job_worktree_refusal(&text) {
        ErrorCode::InJobWorktree
    } else {
        ErrorCode::Refused
    };
    ErrorBody::new(code, text)
}

/// A core error as MCP words it. The tool's prefix is the caller's to add.
fn core_text(error: &CoreError) -> String {
    match error {
        CoreError::Refused(why) => why.clone(),
        CoreError::MissingPath(guarded::DATA_FOLDER) => {
            "set SWITCHBOARD_DATA to the app data folder".to_string()
        }
        other => other.to_string(),
    }
}

/// A core error's body with `message` as its text: the code is the error's own, unless the text
/// is the guard's job worktree refusal.
fn core_body(error: &CoreError, message: String) -> ErrorBody {
    let code = if rules::is_job_worktree_refusal(&message) {
        ErrorCode::InJobWorktree
    } else {
        ErrorBody::from(error).code
    };
    ErrorBody::new(code, message)
}

/// The reply to what `guarded::ask` did.
fn asked(result: Result<Asked, CoreError>) -> Result<String, ErrorBody> {
    match result {
        Ok(Asked::Merged) => Ok("merge: done".to_string()),
        Ok(Asked::Waiting { refusal, filed }) => match filed {
            Ok(()) => Ok(format!("{refusal}; the request is in Waiting on you")),
            Err(e) => Err(core_body(&e, format!("waiting: {}", core_text(&e)))),
        },
        Err(e) => Err(core_body(&e, core_text(&e))),
    }
}

/// An error body as the JSON text of a tool answer.
fn error_text(body: &ErrorBody) -> String {
    serde_json::to_string(body).unwrap_or_default()
}

/// #385: an autopilot tool. The guard is the CLI's; the answer is the read core's (the status,
/// or the pass's report as JSON). A report with errors is `isError: true`, its text still the
/// whole report.
fn autopilot_call(
    id: &Value,
    name: &str,
    args: &Value,
    core: &dyn ReadCore,
    role: Option<&Role>,
    needs: &Role,
    in_job_worktree: bool,
) -> Value {
    let caller = Caller {
        face: Face::Mcp,
        role: role.cloned(),
        in_job_worktree,
        confirmed_in_app: false,
    };
    let said = |text: String, failed: bool| {
        ok(
            id,
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed }),
        )
    };
    if let Verdict::Refuse(text) | Verdict::ToWaiting(text) =
        rules::guard_autopilot(&caller, name, needs)
    {
        return said(error_text(&refusal_body(text)), true);
    }
    match core.call(name, args) {
        Ok(answer) => {
            let failed = answer["errors"].as_array().is_some_and(|e| !e.is_empty());
            said(answer.to_string(), failed)
        }
        Err(body) => said(error_text(&body), true),
    }
}

/// Maximum serialized JSON-RPC reply line length returned to `claude-code` (#494, part 3).
pub const CLAUDE_CODE_REPLY_BUDGET_BYTES: usize = 80 * 1024;
const REPLY_PAGE_BYTES: usize = 64 * 1024;

#[derive(Default)]
struct McpSession {
    client_name: Option<String>,
    next_reply_id: u64,
    paged_replies: Vec<(u64, Vec<String>)>,
}

impl McpSession {
    fn is_claude_code(&self) -> bool {
        self.client_name.as_deref() == Some("claude-code")
    }
}

fn split_reply_pages(full: &str) -> Vec<String> {
    if full.is_empty() {
        return vec![String::new()];
    }
    let offsets: Vec<usize> = full
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(full.len()))
        .collect();
    let mut pages = Vec::new();
    let mut start_idx = 0usize;
    while start_idx + 1 < offsets.len() {
        let start_byte = offsets[start_idx];
        let mut lo = start_idx + 1;
        let mut hi = offsets.len() - 1;
        let mut best = lo;
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            let slice = &full[start_byte..offsets[mid]];
            let escaped_len = serde_json::to_string(slice).map_or(usize::MAX, |s| s.len());
            if escaped_len <= REPLY_PAGE_BYTES {
                best = mid;
                lo = mid + 1;
            } else if mid == 0 {
                break;
            } else {
                hi = mid - 1;
            }
        }
        pages.push(full[start_byte..offsets[best]].to_string());
        start_idx = best;
    }
    pages
}

fn cap_claude_code_reply(session: &mut McpSession, mut reply: Value) -> Value {
    if !session.is_claude_code() {
        return reply;
    }
    if reply.to_string().len() < CLAUDE_CODE_REPLY_BUDGET_BYTES {
        return reply;
    }
    if reply["result"]["isError"] != Value::Bool(false) {
        return reply;
    }
    let Some(blocks) = reply["result"]["content"].as_array() else {
        return reply;
    };
    let full = if blocks.len() == 1 {
        blocks[0]["text"].as_str().unwrap_or_default().to_string()
    } else {
        let parts: Vec<&str> = blocks.iter().filter_map(|b| b["text"].as_str()).collect();
        serde_json::to_string(&parts).unwrap_or_default()
    };
    let pages = split_reply_pages(&full);
    session.next_reply_id += 1;
    let rid = session.next_reply_id;
    let page_count = pages.len();
    let preview: String = full.chars().take(512).collect();
    session.paged_replies.push((rid, pages));
    let summary = json!({
        "truncated": true,
        "total_bytes": full.len(),
        "page_count": page_count,
        "resource_uri": format!("switchboard://reply/{rid}?page=1"),
        "preview": preview,
    });
    reply["result"]["content"] = json!([{
        "type": "text",
        "text": summary.to_string(),
    }]);
    reply
}

fn list_paged_resources(session: &McpSession) -> Value {
    let mut resources = Vec::new();
    for (rid, pages) in &session.paged_replies {
        let total = pages.len();
        for page_no in 1..=total {
            resources.push(json!({
                "uri": format!("switchboard://reply/{rid}?page={page_no}"),
                "name": format!("Reply {rid} (page {page_no} of {total})"),
                "mimeType": "application/json",
            }));
        }
    }
    json!({ "resources": resources })
}

fn read_paged_resource(id: &Value, params: &Value, session: &McpSession) -> Value {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return error(id, INVALID_PARAMS, "resources/read needs uri (string)");
    };
    let parsed = uri
        .strip_prefix("switchboard://reply/")
        .and_then(|rest| rest.split_once("?page="))
        .and_then(|(rid_s, page_s)| {
            Some((rid_s.parse::<u64>().ok()?, page_s.parse::<usize>().ok()?))
        });
    let Some((rid, page_no)) = parsed.filter(|(_, p)| *p >= 1) else {
        return error(id, INVALID_PARAMS, &format!("invalid resource uri: {uri}"));
    };
    let Some((_, pages)) = session.paged_replies.iter().find(|(r, _)| *r == rid) else {
        return error(
            id,
            INVALID_PARAMS,
            &format!("unknown reply resource: {uri}"),
        );
    };
    let Some(text) = pages.get(page_no - 1) else {
        return error(id, INVALID_PARAMS, &format!("page out of range: {uri}"));
    };
    ok(
        id,
        json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": text,
            }]
        }),
    )
}

const PROTOCOL_VERSION: &str = "2024-11-05";
const SERVER_NAME: &str = "switchboard";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Read one JSON-RPC message per line from `reader` and write each reply as one line to
/// `writer`. Notifications (no `id`) get no reply. A malformed line gets -32700 and the loop
/// carries on. Returns when the reader ends or fails.
///
/// MCP-3: the job-worktree check runs once here, on the current directory. Inside one the role
/// is dropped, so the list and the calls hold the read tools only.
pub fn serve<R: BufRead, W: Write>(
    reader: R,
    writer: W,
    core: &dyn ReadCore,
    role: Option<Role>,
    write: &dyn WriteCore,
) -> std::io::Result<()> {
    let in_job_worktree = match std::env::current_dir() {
        Ok(dir) => rules::is_job_worktree(&dir),
        // Cannot tell where we are: fail closed, no write tools.
        Err(_) => true,
    };
    serve_with(reader, writer, core, role, write, in_job_worktree)
}

/// `serve` told whether it runs inside a job worktree instead of looking at the current
/// directory. Tests use it so a checkout whose folder name looks like a job worktree (it
/// contains `-fleet-`) cannot change their result (#433).
pub fn serve_with<R: BufRead, W: Write>(
    reader: R,
    mut writer: W,
    core: &dyn ReadCore,
    role: Option<Role>,
    write: &dyn WriteCore,
    in_job_worktree: bool,
) -> std::io::Result<()> {
    let role = if in_job_worktree {
        if role.is_some() {
            eprintln!("switchboard mcp: inside a job worktree; no write tools");
        }
        None
    } else {
        role
    };
    let mut session = McpSession::default();
    // Split on bytes, not `lines()`: a line that is not UTF-8 gets a parse error and the loop
    // carries on (#336).
    for raw in reader.split(b'\n') {
        let mut raw = raw?;
        if raw.last() == Some(&b'\r') {
            raw.pop();
        }
        if raw.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let reply = match String::from_utf8(raw) {
            Ok(line) => handle(
                &line,
                core,
                role.as_ref(),
                write,
                in_job_worktree,
                &mut session,
            ),
            Err(_) => Some(error(
                &Value::Null,
                PARSE_ERROR,
                "parse error: line is not valid UTF-8",
            )),
        };
        if let Some(reply) = reply {
            writeln!(writer, "{reply}")?;
            writer.flush()?;
        }
    }
    Ok(())
}

/// The reply to one line, or `None` for a notification.
fn handle(
    line: &str,
    core: &dyn ReadCore,
    role: Option<&Role>,
    write: &dyn WriteCore,
    in_job_worktree: bool,
    session: &mut McpSession,
) -> Option<Value> {
    let msg: Value = match serde_json::from_str(line) {
        Ok(msg) => msg,
        Err(e) => {
            return Some(error(
                &Value::Null,
                PARSE_ERROR,
                &format!("parse error: {e}"),
            ))
        }
    };
    // JSON-RPC 2.0 sec. 6 batches are not supported: MCP's stdio transport (2024-11-05, the
    // version this server speaks) sends one message per line, and later revisions drop batching.
    // A batch, like any other non-object, gets one Invalid Request with a null id (#353).
    let Some(obj) = msg.as_object() else {
        let what = if msg.is_array() {
            "invalid request: batch requests are not supported, send one request per line"
        } else {
            "invalid request: a request is a JSON object"
        };
        return Some(error(&Value::Null, INVALID_REQUEST, what));
    };
    // An id is a string or a number; anything else cannot be echoed back, so it is null.
    let id = match obj.get("id") {
        Some(id) if id.is_string() || id.is_number() => Some(id.clone()),
        Some(Value::Null) | None => None,
        Some(_) => {
            return Some(error(
                &Value::Null,
                INVALID_REQUEST,
                "invalid request: id must be a string or a number",
            ))
        }
    };
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        // A response to a server request (none are sent) is not a request: no reply.
        if id.is_some() && (obj.contains_key("result") || obj.contains_key("error")) {
            return None;
        }
        return Some(error(
            &id.unwrap_or(Value::Null),
            INVALID_REQUEST,
            "invalid request: method must be a string",
        ));
    };
    // A message without an id is a notification, e.g. `notifications/initialized`: no reply.
    let id = id?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            session.client_name = params["clientInfo"]["name"].as_str().map(str::to_string);
            let capabilities = if session.is_claude_code() {
                json!({ "tools": {}, "resources": {} })
            } else {
                json!({ "tools": {} })
            };
            ok(
                &id,
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": capabilities,
                    "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                }),
            )
        }
        "ping" => ok(&id, json!({})),
        "tools/list" => ok(&id, json!({ "tools": tools(role) })),
        "tools/call" => {
            let reply = call_tool(&id, &params, core, role, write, in_job_worktree);
            cap_claude_code_reply(session, reply)
        }
        "resources/list" if session.is_claude_code() => ok(&id, list_paged_resources(session)),
        "resources/read" if session.is_claude_code() => read_paged_resource(&id, &params, session),
        _ => error(
            &id,
            METHOD_NOT_FOUND,
            &format!("method not found: {method}"),
        ),
    })
}

/// `tools/call`: a read tool goes to the read core; a write tool the role holds goes through
/// CORE-3 (MCP-2). Anything else is unknown.
fn call_tool(
    id: &Value,
    params: &Value,
    core: &dyn ReadCore,
    role: Option<&Role>,
    write: &dyn WriteCore,
    in_job_worktree: bool,
) -> Value {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return error(id, INVALID_PARAMS, "tools/call needs name (string)");
    };
    let raw_args = params.get("arguments").unwrap_or(&Value::Null);
    let spec = mcp_spec(name);
    let held = role.is_some_and(|r| write_tools(r).contains(&name));
    let read = spec.is_some_and(|spec| spec.effects == [Effect::Read] && may_call(spec, role));
    if !read && !held {
        return error(id, INVALID_PARAMS, &format!("unknown tool: {name}"));
    }
    let args = match tool_schema(name).map(|schema| check_args(name, &schema, raw_args)) {
        Some(Ok(args)) => args,
        Some(Err(message)) => return error(id, INVALID_PARAMS, &message),
        None => raw_args.clone(),
    };
    if let Some(needs) = autopilot_needs(name, role) {
        return autopilot_call(id, name, &args, core, role, &needs, in_job_worktree);
    }
    if read {
        return read_call(id, name, &args, core);
    }
    match role {
        Some(role) if held => write_call(id, name, &args, role, write, in_job_worktree),
        _ => error(id, INVALID_PARAMS, &format!("unknown tool: {name}")),
    }
}

/// The registered input schema for one MCP tool.
fn tool_schema(name: &str) -> Option<Value> {
    mcp_spec(name)?.mcp_input.map(|schema| schema())
}

/// Check `args` against a tool's `inputSchema` (#360): an object; every `required` property
/// present; each given property the right `type` (`string`, `integer`, `number`) and at least its
/// `minimum` (integers only). The error names the tool and the argument. An integer written `2.0` is one and
/// comes back as `2`. Properties the schema does not list are left alone.
fn check_args(tool: &str, schema: &Value, args: &Value) -> Result<Value, String> {
    let mut args = match args {
        Value::Null => serde_json::Map::new(),
        Value::Object(map) => map.clone(),
        _ => return Err(format!("{tool}: arguments must be an object")),
    };
    let required = schema["required"].as_array().cloned().unwrap_or_default();
    for name in required.iter().filter_map(Value::as_str) {
        if !args.contains_key(name) {
            return Err(format!("{tool}: {name} is required"));
        }
    }
    let props = schema["properties"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    for (name, prop) in props {
        let Some(value) = args.get(&name).cloned() else {
            continue;
        };
        let kind = prop["type"].as_str().unwrap_or_default();
        let bad = |want: &str| format!("{tool}: {name} must be {want}, got {value}");
        let min = prop["minimum"].as_f64();
        let low = |n: f64| min.is_some_and(|m| n < m);
        let want_min = |want: &str| match min {
            Some(m) => format!("{want} of at least {m}"),
            None => want.to_string(),
        };
        match kind {
            "string" if !value.is_string() => return Err(bad("a string")),
            "integer" => {
                let n = value
                    .as_i64()
                    .map(Value::from)
                    .or_else(|| value.as_u64().map(Value::from))
                    .or_else(|| {
                        let f = value.as_f64()?;
                        (f.fract() == 0.0 && f.abs() < 9.0e15).then(|| Value::from(f as i64))
                    })
                    .ok_or_else(|| bad("an integer"))?;
                if low(n.as_f64().unwrap_or(0.0)) {
                    return Err(bad(&want_min("an integer")));
                }
                args.insert(name, n);
            }
            // A number's `minimum` (a pool cap's 0) is left to the core, whose refusal says why.
            "number" if value.as_f64().is_none() => return Err(bad("a number")),
            "boolean" if !value.is_boolean() => return Err(bad("true or false")),
            _ => {}
        }
    }
    Ok(Value::Object(args))
}

/// A read tool: the core's answer as one JSON text content block, then `{"warnings": [...]}` as
/// a second one when there are any, then the note as the last when there is one; a core error as
/// text with `isError: true`.
fn read_call(id: &Value, name: &str, args: &Value, core: &dyn ReadCore) -> Value {
    match core.call_with_notes(name, args) {
        Ok((answer, warnings, note)) => {
            let mut content = vec![json!({ "type": "text", "text": answer.to_string() })];
            if !warnings.is_empty() {
                let text = json!({ "warnings": warnings }).to_string();
                content.push(json!({ "type": "text", "text": text }));
            }
            if let Some(note) = note {
                content.push(json!({ "type": "text", "text": note.to_string() }));
            }
            ok(id, json!({ "content": content, "isError": false }))
        }
        Err(body) => ok(
            id,
            json!({ "content": [{ "type": "text", "text": error_text(&body) }], "isError": true }),
        ),
    }
}

/// MCP-2: a write tool. `merge` is guarded by CORE-3 here; the pool edits by
/// `rules::guard_pool_edit`, the same check the CLI makes (the role already holds them, see
/// `write_tools`). The reply is the core's text: `merge: done`, the pool edit's new values
/// (#362), or the re-read rows as JSON.
fn write_call(
    id: &Value,
    name: &str,
    args: &Value,
    role: &Role,
    write: &dyn WriteCore,
    in_job_worktree: bool,
) -> Value {
    let caller = Caller {
        face: Face::Mcp,
        role: Some(role.clone()),
        in_job_worktree,
        confirmed_in_app: false,
    };
    let outcome: Result<String, ErrorBody> = match name {
        "merge" => match (args["repo"].as_str(), args["pr"].as_u64()) {
            (Some(repo), Some(pr)) => guarded_merge(&caller, repo, pr, write),
            _ => {
                return error(
                    id,
                    INVALID_PARAMS,
                    "merge needs repo (string) and pr (integer)",
                )
            }
        },
        "set_pool_cap" => match (args["pool"].as_str(), args["cap"].as_f64()) {
            (Some(pool), Some(cap)) => guard_pool(&caller, pool)
                .and_then(|()| write.set_pool_cap(pool, cap))
                .map_err(refusal_body),
            _ => {
                return error(
                    id,
                    INVALID_PARAMS,
                    "set_pool_cap needs pool (string) and cap (number)",
                )
            }
        },
        "pool_edit" => {
            let edit = PoolEdit {
                pool: args["pool"].as_str().unwrap_or_default().to_string(),
                plan: args["plan"].as_str().map(str::to_string),
                cap: args["cap"].as_f64(),
                reset: args["reset"].as_str().map(str::to_string),
                cost_usd: args["cost_usd"].as_f64(),
            };
            guard_pool(&caller, &edit.pool)
                .and_then(|()| write.pool_edit(name, &edit))
                .map_err(refusal_body)
        }
        "request_archive" | "request_restore" | "drop_request" => {
            let kind = match name {
                "request_archive" => Some("archive"),
                "request_restore" => Some("restore"),
                _ => args["kind"].as_str(),
            };
            match (kind, args["repo"].as_str()) {
                (Some(kind @ ("archive" | "restore")), Some(repo)) => {
                    guarded_request(name, kind == "archive", repo, &caller, write)
                }
                _ => {
                    return error(
                        id,
                        INVALID_PARAMS,
                        "drop_request needs kind (archive or restore) and repo (string)",
                    )
                }
            }
        }
        // #384: the front door, the same check the CLI makes.
        tool if mcp_spec(tool).is_some_and(|spec| spec.front_door) => {
            let call = match frontdoor::call_from(tool, args) {
                Ok(call) => call,
                Err(message) => return error(id, INVALID_PARAMS, &message),
            };
            match rules::guard_front_door(&caller, tool) {
                Verdict::Allow => write.front_door(&call).map(|answer| answer.to_string()),
                Verdict::Refuse(text) | Verdict::ToWaiting(text) => Err(text),
            }
            .map_err(refusal_body)
        }
        // `budget_refresh`: a re-read, held by the role alone (`write_tools`).
        _ => write
            .budget_refresh()
            .map(|rows| rows.to_string())
            .map_err(refusal_body),
    };
    match outcome {
        Ok(text) => ok(
            id,
            json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
        ),
        Err(body) => ok(
            id,
            json!({ "content": [{ "type": "text", "text": error_text(&body) }], "isError": true }),
        ),
    }
}

/// `rules::guard_pool_edit` as a `Result`: the refusal is its text, as the CLI prints it.
fn guard_pool(caller: &Caller, pool: &str) -> Result<(), String> {
    match rules::guard_pool_edit(caller, pool) {
        Verdict::Allow => Ok(()),
        Verdict::Refuse(text) | Verdict::ToWaiting(text) => Err(text),
    }
}

/// #347: `request_archive` and `request_restore` file the request in Waiting on you and
/// `drop_request` turns it down. None of them confirms: the guard never allows an archive or a
/// restore from MCP (CORE-3), and the typed confirm stays with me in the app. A repo
/// Switchboard does not know files nothing; `drop_request` takes an `owner/name` it no longer
/// knows as written, so its request can still be dropped.
fn guarded_request(
    tool: &str,
    archive: bool,
    repo: &str,
    caller: &Caller,
    write: &dyn WriteCore,
) -> Result<String, ErrorBody> {
    let dropping = tool == "drop_request";
    let typed = repo.to_string();
    let action = if archive {
        GuardedAction::DeleteRepo { repo: typed }
    } else {
        GuardedAction::RestoreOverLive { repo: typed }
    };
    let action = match guarded::resolve(action, dropping, &Guarded(write)) {
        Ok(Some(action)) => action,
        Ok(None) => {
            return Err(ErrorBody::new(
                ErrorCode::NotFound,
                format!("{tool}: no such repo: {repo}"),
            ))
        }
        Err(e) => return Err(core_body(&e, format!("{tool}: {}", core_text(&e)))),
    };
    if dropping {
        return write
            .drop_requests(&action, caller)
            .map(|lines| lines.join("\n"))
            .map_err(|e| {
                let text = match &e {
                    CoreError::Refused(why) => why.clone(),
                    other => format!("{tool}: {}", core_text(other)),
                };
                core_body(&e, text)
            });
    }
    asked(guarded::ask(
        caller,
        &action,
        "MCP",
        write.now(),
        &Guarded(write),
    ))
}

/// A merge through `guarded::ask`, which runs the guard first and applies GH-5's rule through
/// `GuardedWrites::merge`. A refusal is the guard's text, the same one the CLI gives.
fn guarded_merge(
    caller: &Caller,
    repo: &str,
    pr: u64,
    write: &dyn WriteCore,
) -> Result<String, ErrorBody> {
    let action = GuardedAction::Merge {
        repo: repo.to_string(),
        pr,
    };
    asked(guarded::ask(
        caller,
        &action,
        "MCP",
        write.now(),
        &Guarded(write),
    ))
}

/// `tools/list` is the registry filtered by effects and the caller's role.
fn tools(role: Option<&Role>) -> Value {
    Value::Array(
        REGISTRY
            .iter()
            .filter(|spec| spec.mcp.is_some() && may_call(spec, role))
            .map(|spec| {
                json!({
                    "name": spec.mcp.unwrap(),
                    "description": spec.mcp_description.unwrap_or_default(),
                    "inputSchema": (spec.mcp_input.expect("MCP tools declare an input schema"))()
                })
            })
            .collect(),
    )
}

fn ok(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// `serve` outside a job worktree whatever the current directory is: for tests.
pub fn serve_outside_job_worktree<R: BufRead, W: Write>(
    reader: R,
    writer: W,
    core: &dyn ReadCore,
    role: Option<Role>,
    write: &dyn WriteCore,
) -> std::io::Result<()> {
    serve_with(reader, writer, core, role, write, false)
}

/// The guard behind the guarded write tools. `serve` gives a caller the guard refuses no tool to
/// call (only the project manager holds them, and a job worktree drops the role), so no test
/// through `serve` fails when a write skips the guard: these call `write_call` with such a caller.
#[cfg(test)]
mod guard_tests {
    use super::*;
    use std::cell::Cell;

    /// Counts the writes that reach it and refuses none.
    #[derive(Default)]
    struct Spy {
        merged: Cell<u32>,
        filed: Cell<u32>,
        dropped: Cell<u32>,
    }

    impl GuardedWrites for Spy {
        fn merge(&self, _: &str, _: u64) -> Result<(), CoreError> {
            self.merged.set(self.merged.get() + 1);
            Ok(())
        }

        fn file(&self, _: Item) -> Result<(), CoreError> {
            self.filed.set(self.filed.get() + 1);
            Ok(())
        }

        fn full_repo(&self, repo: &str) -> Result<Option<String>, CoreError> {
            Ok(Some(repo.to_string()))
        }

        fn drop_requests(&self, _: &GuardedAction, _: &Caller) -> Result<Vec<String>, CoreError> {
            self.dropped.set(self.dropped.get() + 1);
            Ok(Vec::new())
        }
    }

    impl WriteCore for Spy {
        fn pool_edit(&self, _: &str, _: &PoolEdit) -> Result<String, String> {
            Err("not in this test".to_string())
        }

        fn budget_refresh(&self) -> Result<Value, String> {
            Err("not in this test".to_string())
        }
    }

    /// One write tool call as `role`: whether the reply is an error, and its text.
    fn call(
        tool: &str,
        args: Value,
        role: Role,
        in_job_worktree: bool,
        spy: &Spy,
    ) -> (bool, String) {
        let reply = write_call(&json!(1), tool, &args, &role, spy, in_job_worktree);
        let result = &reply["result"];
        (
            result["isError"].as_bool().expect("a tool answer"),
            result["content"][0]["text"]
                .as_str()
                .expect("a text block")
                .to_string(),
        )
    }

    fn merge_args() -> Value {
        json!({ "repo": "o/r", "pr": 7 })
    }

    #[test]
    fn a_merge_the_guard_allows_reaches_the_merge_once() {
        let spy = Spy::default();
        let reply = call("merge", merge_args(), Role::ProjectManager, false, &spy);
        assert_eq!(reply, (false, "merge: done".to_string()));
        assert_eq!((spy.merged.get(), spy.filed.get()), (1, 0));
    }

    #[test]
    fn a_merge_inside_a_job_worktree_never_reaches_the_merge() {
        let spy = Spy::default();
        let (is_error, text) = call("merge", merge_args(), Role::ProjectManager, true, &spy);
        assert!(is_error, "{text}");
        let body: Value = serde_json::from_str(&text).expect("an error body");
        assert_eq!(body["code"], "in_job_worktree");
        assert_eq!(
            body["message"],
            "merge o/r#7: refused inside a job worktree"
        );
        assert_eq!((spy.merged.get(), spy.filed.get()), (0, 0));
    }

    #[test]
    fn a_merge_from_a_role_that_may_not_merge_never_reaches_the_merge() {
        for role in [Role::BudgetManager, Role::Satellite] {
            let spy = Spy::default();
            let (is_error, text) = call("merge", merge_args(), role, false, &spy);
            assert!(is_error, "{text}");
            let body: Value = serde_json::from_str(&text).expect("an error body");
            assert_eq!(body["code"], "refused");
            assert_eq!(
                body["message"],
                "merge o/r#7: only the project-manager role may merge"
            );
            assert_eq!((spy.merged.get(), spy.filed.get()), (0, 0));
        }
    }

    #[test]
    fn a_request_files_one_item_and_never_merges() {
        for (tool, said) in [
            ("request_archive", "archive o/r"),
            ("request_restore", "restore over o/r"),
        ] {
            let spy = Spy::default();
            let reply = call(
                tool,
                json!({ "repo": "o/r" }),
                Role::ProjectManager,
                false,
                &spy,
            );
            assert_eq!(
                reply,
                (
                    false,
                    format!("{said}: needs a confirm in the app; the request is in Waiting on you")
                )
            );
            assert_eq!(
                (spy.merged.get(), spy.filed.get(), spy.dropped.get()),
                (0, 1, 0)
            );
        }
    }

    #[test]
    fn a_request_inside_a_job_worktree_files_nothing() {
        for (tool, said) in [
            ("request_archive", "archive o/r"),
            ("request_restore", "restore over o/r"),
        ] {
            let spy = Spy::default();
            let (is_error, text) = call(
                tool,
                json!({ "repo": "o/r" }),
                Role::ProjectManager,
                true,
                &spy,
            );
            assert!(is_error, "{text}");
            let body: Value = serde_json::from_str(&text).expect("an error body");
            assert_eq!(body["code"], "in_job_worktree");
            assert_eq!(
                body["message"],
                format!("{said}: refused inside a job worktree")
            );
            assert_eq!(
                (spy.merged.get(), spy.filed.get(), spy.dropped.get()),
                (0, 0, 0)
            );
        }
    }
}
