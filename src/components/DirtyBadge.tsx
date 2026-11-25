import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Change } from "../api";

const OPEN_DELAY_MS = 150;
const CLOSE_DELAY_MS = 200;
const MAX_LISTED = 300;

const KINDS: Record<string, string> = {
  M: "modified",
  A: "added",
  D: "deleted",
  R: "renamed",
  C: "copied",
  T: "type changed",
};

/** Describe a two-letter porcelain code in words. */
export function describeChange(code: string): string {
  const [x, y] = [code[0] ?? " ", code[1] ?? " "];
  if (code === "??") return "untracked";
  if (x === "U" || y === "U" || code === "AA" || code === "DD") return "conflict";
  const staged = x !== " " ? `staged ${KINDS[x] ?? x}` : "";
  const unstaged = y !== " " ? (KINDS[y] ?? y) : "";
  return [staged, unstaged].filter(Boolean).join(", ");
}

/** Badge with the change count; hovering lists the changed files. */
export function DirtyBadge({ path, count }: { path: string; count: number }) {
  const [open, setOpen] = useState(false);
  const timer = useRef<number>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  const schedule = (next: boolean) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(
      () => setOpen(next),
      next ? OPEN_DELAY_MS : CLOSE_DELAY_MS,
    );
  };

  const changes = useQuery({
    queryKey: ["changes", path],
    queryFn: () => api.listChanges(path),
    enabled: open,
    staleTime: 0,
    gcTime: 0,
  });

  return (
    <span
      className="badge dirty dirty-wrap"
      onMouseEnter={() => schedule(true)}
      onMouseLeave={() => schedule(false)}
    >
      ● {count}
      {open && (
        <span className="changes-pop">
          <span className="changes-box">
            <span className="changes-head">
              {count} uncommitted change{count === 1 ? "" : "s"}
            </span>
            {changes.isPending && <span className="muted">Loading…</span>}
            {changes.isError && <span className="error">Could not read changes</span>}
            {changes.data && <ChangeList changes={changes.data} />}
          </span>
        </span>
      )}
    </span>
  );
}

function ChangeList({ changes }: { changes: Change[] }) {
  const shown = changes.slice(0, MAX_LISTED);
  return (
    <span className="changes-list">
      {shown.map((c) => (
        <span key={c.path} className="change">
          <span className="kind">{describeChange(c.code)}</span>
          <span className="cpath">{c.path}</span>
        </span>
      ))}
      {changes.length > shown.length && (
        <span className="muted">…and {changes.length - shown.length} more</span>
      )}
    </span>
  );
}
