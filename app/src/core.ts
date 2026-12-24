// The face's only door into the core: Tauri commands (app/src-tauri/src/commands.rs). A core
// error comes back as { error: { command, lines } } and is shown in place (SHELL-3).
import { invoke } from "@tauri-apps/api/core";
import type { Warning } from "./WarningLine";

export type CoreError = { command: string; lines: string[]; warnings?: Warning[] };
export type CoreResult<T> = { ok: T } | { error: CoreError };

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<CoreResult<T>> {
  try {
    return { ok: await invoke<T>(command, args) };
  } catch (e) {
    const err = e as Partial<CoreError> | string;
    if (typeof err === "string") return { error: { command, lines: err.split("\n").slice(0, 5) } };
    const error: CoreError = { command: err.command ?? command, lines: err.lines ?? [] };
    if (err.warnings) error.warnings = err.warnings;
    return { error };
  }
}

// CORE-2 as the `fleet_errors` command sends it (commands.rs `FleetErrorRow`), newest first.
export type FleetErrorRow = { command: string[]; exit_code: number | null; stderr: string };

// CORE-5: the names of the settings not set (`settings_missing`).
export const settingsMissing = () => call<string[]>("settings_missing");

// What `fleet_errors` answers (commands.rs `FleetErrorsReply`).
type FleetErrorsReply = { errors: FleetErrorRow[]; warnings: Warning[] };

/** The answer as the core sends it. A bare list has no warnings. */
function fleetErrorsOf(raw: FleetErrorRow[] | Partial<FleetErrorsReply>): FleetErrorsReply {
  if (Array.isArray(raw)) return { errors: raw, warnings: [] };
  return { errors: raw.errors ?? [], warnings: raw.warnings ?? [] };
}

// CORE-2: the recorded fleet errors (`fleet_errors`), with what their read left out beside them;
// no `warnings` key when nothing was.
export async function fleetErrors(): Promise<CoreResult<FleetErrorRow[]> & { warnings?: Warning[] }> {
  const result = await call<FleetErrorRow[] | Partial<FleetErrorsReply>>("fleet_errors");
  if ("error" in result) return result;
  const { errors, warnings } = fleetErrorsOf(result.ok);
  return warnings.length > 0 ? { ok: errors, warnings } : { ok: errors };
}
