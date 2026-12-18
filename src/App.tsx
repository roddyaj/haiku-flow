import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, errMsg } from "./api";
import { Issues } from "./components/Issues";
import { MrList } from "./components/MrList";
import {
  describeMrs,
  useMyFinishedMrs,
  useMyMrs,
  useMrsToReview,
  useNewMrNotifications,
} from "./mrQueries";
import { RepoList } from "./components/RepoList";
import { Settings } from "./components/Settings";
import { Setup } from "./components/Setup";

type Tab = "issues" | "repos" | "mrs" | "review" | "settings";

const TABS: { id: Tab; label: string }[] = [
  { id: "issues", label: "Issues" },
  { id: "repos", label: "Repos" },
  { id: "mrs", label: "My MRs" },
  { id: "review", label: "MRs to Review" },
  { id: "settings", label: "Settings" },
];

export default function App() {
  const config = useQuery({ queryKey: ["config"], queryFn: api.getConfig });
  const [tab, setTab] = useState<Tab>("repos");
  const review = useMrsToReview();
  const mine = useMyMrs();
  const finished = useMyFinishedMrs();
  useNewMrNotifications(review.data?.mrs);
  const tips: Partial<Record<Tab, string>> = {
    review: describeMrs("review", review.data?.username),
  };
  const counts: Partial<Record<Tab, number>> = {
    review: review.data?.mrs.length,
    mrs: mine.data?.mrs.length,
  };

  if (config.isPending) return <p className="center muted">Loading…</p>;
  if (config.isError)
    return <p className="center error">{errMsg(config.error)}</p>;
  if (!config.data) return <Setup />;

  return (
    <div className="app">
      <header className="topbar">
        <nav>
          {TABS.map((t) => (
            <button
              key={t.id}
              className={t.id === tab ? "tab active" : "tab"}
              title={tips[t.id]}
              onClick={() => setTab(t.id)}
            >
              <span className="tab-label" data-label={t.label}>
                {t.label}
              </span>
              {!!counts[t.id] && <span className="tab-count">{counts[t.id]}</span>}
            </button>
          ))}
        </nav>
      </header>
      <main>
        {tab === "issues" && <Issues />}
        {tab === "repos" && <RepoList />}
        {tab === "review" && <MrList kind="review" query={review} />}
        {tab === "mrs" && <MrList kind="mine" query={mine} finishedQuery={finished} />}
        {tab === "settings" && <Settings config={config.data} />}
      </main>
    </div>
  );
}
