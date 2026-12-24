// The quiet line for what the core's read model left out, at the top of a view or directly above
// the error banner: the files by name, each one's reason in its title, then in full each reason
// that says a read stopped at a cap (the repo is whole but for the rest of one list). Nothing to
// warn of renders no element at all.

/** core's `read::Warning`. */
export type Warning = { file: string; reason: string };

/** core's `read::is_cap_warning`: the reason is `<file>: the read stopped at ...; the rest is not shown`. */
export function isCapWarning(w: Warning): boolean {
  return w.reason.startsWith(`${w.file}: the read stopped at `) && w.reason.endsWith("the rest is not shown");
}

export function WarningLine({ warnings }: { warnings: Warning[] }) {
  if (warnings.length === 0) return null;
  const files = warnings.filter((w) => !isCapWarning(w));
  const caps = warnings.filter(isCapWarning);
  return (
    <p role="status">
      {files.length > 0 ? "Left out: " : null}
      {files.map((w, i) => (
        <span key={i}>
          {i > 0 ? ", " : null}
          <span title={w.reason}>{w.file}</span>
        </span>
      ))}
      {caps.map((w, i) => (
        <span key={`cap-${i}`}>
          {files.length > 0 || i > 0 ? ". " : null}
          {w.reason}
        </span>
      ))}
    </p>
  );
}
