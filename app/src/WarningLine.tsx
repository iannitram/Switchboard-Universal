// The quiet line a view shows at its top for what the core's read model left out: the files by
// name, each one's reason in its title. Nothing to warn of renders no element at all.

/** core's `read::Warning`. */
export type Warning = { file: string; reason: string };

export function WarningLine({ warnings }: { warnings: Warning[] }) {
  if (warnings.length === 0) return null;
  return (
    <p role="status">
      Left out:{" "}
      {warnings.map((w, i) => (
        <span key={i}>
          {i > 0 ? ", " : null}
          <span title={w.reason}>{w.file}</span>
        </span>
      ))}
    </p>
  );
}
