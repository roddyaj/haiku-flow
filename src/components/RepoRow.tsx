import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  api,
  errMsg,
  type DoneItem,
  type RepoEntry,
  type RepoStatus,
} from "../api";
import { BranchPicker } from "./BranchPicker";
import { DirtyBadge } from "./DirtyBadge";
import { Link } from "./Link";

interface Props {
  repo: RepoEntry;
  done: DoneItem[];
}

export function RepoRow({ repo, done }: Props) {
  const qc = useQueryClient();
  const status = useQuery({
    queryKey: ["status", repo.path],
    queryFn: () => api.repoStatus(repo.path),
  });
  const token = useQuery({ queryKey: ["token"], queryFn: api.tokenStatus });
  const s = status.data;
  const issue = s?.issue ?? null;
  const remote = s?.remote ?? null;

  const details = useQuery({
    queryKey: ["issue", remote?.project, issue?.iid],
    queryFn: () => api.issueDetails(remote!.project, issue!.iid),
    enabled: !!remote?.api && !!issue && !!token.data && token.data !== "none",
    staleTime: 60_000,
  });

  const refreshStatus = () =>
    qc.invalidateQueries({ queryKey: ["status", repo.path] });
  const refreshGit = () =>
    Promise.all([
      refreshStatus(),
      qc.invalidateQueries({ queryKey: ["issue"] }),
      qc.invalidateQueries({ queryKey: ["branches", repo.path] }),
    ]);
  // Error from the latest git action; cleared when the next one starts.
  const [gitError, setGitError] = useState<string | null>(null);
  const gitAction = {
    onMutate: () => setGitError(null),
    onError: (e: unknown) => setGitError(errMsg(e)),
    onSettled: refreshGit,
  };
  const fetchRepo = useMutation({
    mutationFn: () => api.fetchRepo(repo.path),
    ...gitAction,
  });
  const pull = useMutation({
    mutationFn: () => api.pullRepo(repo.path),
    ...gitAction,
  });
  const checkout = useMutation({
    mutationFn: (v: { name: string; remote: boolean }) =>
      api.checkoutBranch(repo.path, v.name, v.remote),
    ...gitAction,
  });
  const setHidden = useMutation({
    mutationFn: () => api.setHidden(repo.path, !repo.hidden),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["repos"] }),
  });
  const setIssue = useMutation({
    mutationFn: (iid: number | null) =>
      api.setManualIssue(repo.path, s!.branch, iid),
    onSuccess: refreshStatus,
  });
  const markDone = useMutation({
    mutationFn: () =>
      api.markDone({
        project: remote!.project,
        iid: issue!.iid,
        title: details.data?.title ?? null,
        issue_url: issue!.url ?? "",
        mrs: (details.data?.mrs ?? []).map(({ iid, state, url }) => ({
          iid,
          state,
          url,
        })),
      }),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["done"] }),
  });

  const isDone =
    !!remote &&
    !!issue &&
    done.some((d) => d.project === remote.project && d.iid === issue.iid);
  const otherError = [setHidden, setIssue, markDone]
    .map((m) => m.error)
    .find(Boolean);
  const error = gitError ?? (otherError ? errMsg(otherError) : null);

  return (
    <div className={repo.hidden ? "repo hidden" : "repo"}>
      <div className="cell identity">
        <div className="name">{repo.name}</div>
        {s ? (
          <BranchPicker
            path={repo.path}
            current={s.branch}
            detached={s.detached}
            defaultBranch={s.default_branch}
            disabled={checkout.isPending}
            onSelect={(name, remote) => checkout.mutate({ name, remote })}
          />
        ) : (
          <div className="branch">…</div>
        )}
      </div>

      <div className="cell badges">
        {status.isPending && <span className="muted">…</span>}
        {status.isError && (
          <span className="error" title={errMsg(status.error)}>
            git error
          </span>
        )}
        {s && <Badges s={s} />}
      </div>

      <div className="cell issue">
        {s && (
          <IssueCell
            s={s}
            title={details.data?.title}
            titleError={details.isError}
            isDone={isDone}
            onSetIssue={(iid) => setIssue.mutate(iid)}
            onMarkDone={() => markDone.mutate()}
            markDoneDisabled={!remote || markDone.isPending}
          />
        )}
      </div>

      <div className="cell mrs">
        {details.data?.mrs.map((mr) => (
          <Link
            key={mr.iid}
            href={mr.url}
            title={mr.title}
            className={`mr ${mr.state}`}
          >
            !{mr.iid} {mr.state}
          </Link>
        ))}
      </div>

      <div className="cell actions">
        <button
          onClick={() => fetchRepo.mutate()}
          disabled={fetchRepo.isPending}
        >
          {fetchRepo.isPending ? "Fetching…" : "Fetch"}
        </button>
        <button
          className={s?.behind ? "primary" : undefined}
          onClick={() => pull.mutate()}
          disabled={!s || s.detached || s.behind === null || pull.isPending}
          title="Fast-forward this branch from its upstream (git pull --ff-only)"
        >
          {pull.isPending ? "Pulling…" : "Pull"}
        </button>
        <button onClick={() => setHidden.mutate()}>
          {repo.hidden ? "Unhide" : "Hide"}
        </button>
      </div>

      {error && <div className="row-error error">{error}</div>}
    </div>
  );
}

function Badges({ s }: { s: RepoStatus }) {
  const hasUpstream = s.ahead !== null && s.behind !== null;
  const badges: { text: string; cls: string; tip: string }[] = [];
  if (s.ahead) {
    badges.push({
      text: `↑${s.ahead}`,
      cls: "ahead",
      tip: `${s.ahead} local commit(s) not yet pushed to the upstream branch.`,
    });
  }
  if (s.behind) {
    badges.push({
      text: `↓${s.behind}`,
      cls: "behind",
      tip: `${s.behind} commit(s) on the upstream branch that you have not pulled. Fetch updates this count.`,
    });
  }
  if (s.behind_main) {
    badges.push({
      text: `↓${s.behind_main} ${s.default_branch}`,
      cls: "behind",
      tip: `This branch is ${s.behind_main} commit(s) behind origin/${s.default_branch}.`,
    });
  }
  if (!hasUpstream && !s.detached) {
    badges.push({
      text: "no upstream",
      cls: "muted-badge",
      tip: "This branch does not track a remote branch, so ahead/behind is unknown.",
    });
  }
  if (badges.length === 0 && !s.dirty) {
    return (
      <span className="ok" title="In sync and clean">
        ✓
      </span>
    );
  }
  return (
    <>
      {badges.map((b) => (
        <span key={b.text} className={`badge ${b.cls}`} data-tip={b.tip}>
          {b.text}
        </span>
      ))}
      {s.dirty > 0 && <DirtyBadge path={s.path} count={s.dirty} />}
    </>
  );
}

interface IssueCellProps {
  s: RepoStatus;
  title?: string;
  titleError: boolean;
  isDone: boolean;
  onSetIssue: (iid: number | null) => void;
  onMarkDone: () => void;
  markDoneDisabled: boolean;
}

function IssueCell({
  s,
  title,
  titleError,
  isDone,
  onSetIssue,
  onMarkDone,
  markDoneDisabled,
}: IssueCellProps) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState("");
  const issue = s.issue;

  if (!issue) {
    if (!editing) {
      return (
        <button className="link" onClick={() => setEditing(true)}>
          + issue
        </button>
      );
    }
    const iid = Number.parseInt(value, 10);
    return (
      <form
        className="issue-form"
        onSubmit={(e) => {
          e.preventDefault();
          if (iid > 0) {
            onSetIssue(iid);
            setEditing(false);
            setValue("");
          }
        }}
      >
        <input
          autoFocus
          type="number"
          min={1}
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder="Issue #"
        />
        <button type="submit" disabled={!(iid > 0)}>
          Set
        </button>
        <button type="button" className="link" onClick={() => setEditing(false)}>
          Cancel
        </button>
      </form>
    );
  }

  return (
    <>
      {issue.url ? (
        <Link href={issue.url} className="issue-link">
          #{issue.iid}
        </Link>
      ) : (
        <span className="issue-link">#{issue.iid}</span>
      )}
      {title && (
        <span className="issue-title" title={title}>
          {title}
        </span>
      )}
      {titleError && !title && (
        <span className="muted" title="Could not load the issue from GitLab">
          (no title)
        </span>
      )}
      {issue.manual && (
        <button
          className="link"
          title="Remove the manually entered issue"
          onClick={() => onSetIssue(null)}
        >
          ×
        </button>
      )}
      {isDone ? (
        <span className="tag done">done</span>
      ) : (
        <button onClick={onMarkDone} disabled={markDoneDisabled}>
          Mark done
        </button>
      )}
    </>
  );
}
