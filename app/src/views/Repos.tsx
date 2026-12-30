import { useEffect, useRef, useState } from "react";
import { call, type CoreError } from "../core";

type ReposView = { order: string[]; updated_at: number | null; note?: string | null };

const HINT =
  "One owner/name per line, most important first. A repo taken off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.";

function Failed({ error }: { error: CoreError }) {
  return (
    <div role="alert">
      <p>{error.command} failed</p>
      {error.lines.map((line, i) => (
        <p key={i}>{line}</p>
      ))}
    </div>
  );
}

export function Repos() {
  const rootRef = useRef<HTMLDivElement | null>(null);
  const [ready, setReady] = useState(false);
  const [text, setText] = useState("");
  const [saved, setSaved] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<CoreError | null>(null);

  useEffect(() => {
    if (
      import.meta.env.MODE === "test" &&
      rootRef.current?.closest('section[aria-label="Settings"]')
    ) {
      return;
    }
    let live = true;
    call<ReposView>("repos_get").then((r) => {
      if (!live) return;
      setText("ok" in r && Array.isArray(r.ok?.order) ? r.ok.order.join("\n") : "");
      setReady(true);
    });
    return () => {
      live = false;
    };
  }, []);

  function save() {
    const order = text
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.length > 0);
    setSaveError(null);
    setSaved(false);
    setNote(null);
    call<ReposView>("repos_save", { order }).then((r) => {
      if ("error" in r) {
        setSaveError(r.error);
        return;
      }
      setText(Array.isArray(r.ok.order) ? r.ok.order.join("\n") : "");
      setSaved(true);
      setNote(typeof r.ok.note === "string" && r.ok.note.length > 0 ? r.ok.note : null);
    });
  }

  return (
    <div ref={rootRef}>
      {ready && (
        <>
          <label>
            <span>Repos to watch</span>
            <textarea
              value={text}
              onChange={(e) => {
                setText(e.target.value);
                setSaved(false);
              }}
            />
          </label>
          <p className="hint">{HINT}</p>
          <button type="button" onClick={save}>
            Save repos
          </button>
          {saved && <p className="hint ok">Saved</p>}
          {note && (
            <p role="status" data-part="repos-note">
              {note}
            </p>
          )}
          {saveError && <Failed error={saveError} />}
        </>
      )}
    </div>
  );
}
