import { useQuery, useQueryClient, type UseQueryResult } from "@tanstack/react-query";
import { api, errMsg, type MrList as MrListData, type OpenMr } from "../api";
import { describeMrs, REVIEW_REFRESH_MS } from "../mrQueries";
import { formatClock, timeAgo } from "../time";
import { Link } from "./Link";

interface Props {
  /** `mine` lists the user's own merge requests; `review` lists others' ready for review. */
  kind: "mine" | "review";
  /** Query that supplies the open merge requests. */
  query: UseQueryResult<MrListData>;
  /** Query that supplies the recently merged or closed merge requests (`mine` only). */
  finishedQuery?: UseQueryResult<MrListData>;
}

const QUERY_KEYS = {
  mine: ["my-mrs", "my-finished-mrs"],
  review: ["mrs-to-review"],
};

/** Open merge requests with approvals and last update time. */
export function MrList({ kind, query: mrs, finishedQuery }: Props) {
  const qc = useQueryClient();
  const token = useQuery({ queryKey: ["token"], queryFn: api.tokenStatus });
  const hasToken = !!token.data && token.data !== "none";
  const fetching = mrs.isFetching || !!finishedQuery?.isFetching;
  const updatedAt = Math.min(
    ...[mrs, finishedQuery].filter((q) => q?.dataUpdatedAt).map((q) => q!.dataUpdatedAt),
  );

  const refresh = () =>
    Promise.all(
      [...QUERY_KEYS[kind], "mr-approvals"].map((key) =>
        qc.invalidateQueries({ queryKey: [key] }),
      ),
    );

  return (
    <section>
      <div className="toolbar">
        <span className="spacer" />
        {Number.isFinite(updatedAt) && (
          <span className="muted">
            {fetching ? "Updating…" : `Updated ${formatClock(updatedAt)}`}
          </span>
        )}
        {kind === "review" ? (
          <span className="muted">
            · refreshes every {Math.round(REVIEW_REFRESH_MS / 60_000)} min
          </span>
        ) : (
          <button onClick={refresh} disabled={!hasToken || fetching}>
            Refresh
          </button>
        )}
      </div>

      {token.data === "none" && (
        <p className="muted">A GitLab token is needed. Add one in Settings.</p>
      )}
      {kind === "mine" ? (
        <>
          <MrSection
            query={mrs}
            heading="Pending"
            note={describeMrs("mine", mrs.data?.username)}
            empty="No open merge requests."
          />
          {finishedQuery && (
            <MrSection
              query={finishedQuery}
              heading="Complete"
              note={describeMrs("finished", finishedQuery.data?.username)}
              empty="No recently merged or closed merge requests."
            />
          )}
        </>
      ) : (
        <MrSection
          query={mrs}
          note={describeMrs("review", mrs.data?.username)}
          empty="No merge requests to review."
          showAuthor
        />
      )}
    </section>
  );
}

/** Note line followed by a list of merge requests. */
function MrSection({
  query,
  heading,
  note,
  empty,
  showAuthor,
}: {
  query: UseQueryResult<MrListData>;
  /** Title shown above the list, with `note` as its tooltip; without it `note` is shown as text. */
  heading?: string;
  note: string;
  empty: string;
  showAuthor?: boolean;
}) {
  return (
    <>
      {heading ? (
        <h2 className="section-title tip-right" data-tip={note}>
          {heading}
        </h2>
      ) : (
        <p className="muted section-note">{note}</p>
      )}
      {query.isError && <p className="error">{errMsg(query.error)}</p>}
      {query.data?.mrs.length === 0 && <p className="muted">{empty}</p>}
      <ul className="mr-list">
        {query.data?.mrs.map((mr) => (
          <li key={mr.project_id + "!" + mr.iid}>
            <div className="mr-main">
              <Link href={mr.url} className="issue-link" title={mr.title}>
                {mr.title}
              </Link>
              <span className="muted">
                {showAuthor && `@${mr.author} · `}
                {mr.project}!{mr.iid} · {mr.source_branch}
              </span>
            </div>
            <div className="mr-meta">
              {mr.state === "merged" && <span className="badge merged">Merged</span>}
              {mr.state === "closed" && <span className="badge closed">Closed</span>}
              {mr.draft && mr.state === "opened" && (
                <span className="badge draft">Draft</span>
              )}
              <ApprovalsBadge mr={mr} />
              <span
                className="muted updated tip-left"
                data-tip={`Last updated ${new Date(mr.updated_at).toLocaleString()}`}
              >
                {timeAgo(mr.updated_at)}
              </span>
            </div>
          </li>
        ))}
      </ul>
    </>
  );
}

function ApprovalsBadge({ mr }: { mr: OpenMr }) {
  const approvals = useQuery({
    queryKey: ["mr-approvals", mr.project_id, mr.iid],
    queryFn: () => api.mrApprovals(mr.project_id, mr.iid),
    staleTime: 60_000,
  });
  if (approvals.isPending) return <span className="muted">…</span>;
  if (approvals.isError) {
    return (
      <span className="muted" title={errMsg(approvals.error)}>
        ? approvals
      </span>
    );
  }
  const { approved, approvers, required } = approvals.data;
  const met = required != null ? approved >= required : approved > 0;
  const names = approvers.map((a) => a.name).join(", ");
  const tip = [
    approved > 0 ? `Approved by ${names}` : "No approvals yet",
    required != null ? `${required} required` : null,
  ]
    .filter(Boolean)
    .join(". ");
  return (
    <span className={met ? "badge ok" : "badge"} data-tip={tip}>
      {met ? "✓ " : ""}
      {required != null ? `${approved}/${required}` : approved} approved
    </span>
  );
}
