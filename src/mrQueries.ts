import { useEffect, useRef } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { api, type OpenMr } from "./api";

/** Interval between automatic refreshes of MRs to Review, in milliseconds. */
export const REVIEW_REFRESH_MS = 5 * 60 * 1000;

/** How far back My MRs looks for recently merged or closed merge requests, in days. */
export const FINISHED_WINDOW_DAYS = 7;

/** Largest batch of new merge requests that is announced one notification each. */
const MAX_INDIVIDUAL_NOTIFICATIONS = 3;

/** Describe what a merge request list shows. */
export function describeMrs(
  kind: "mine" | "finished" | "review",
  username?: string,
): string {
  const who = username ? `@${username}` : "you";
  switch (kind) {
    case "mine":
      return `Open merge requests by ${who}`;
    case "finished":
      return `Merged or closed merge requests by ${who}, updated in the last ${FINISHED_WINDOW_DAYS} days`;
    case "review":
      return `Open, non-draft merge requests in your group, not by ${who}`;
  }
}

/** MRs to Review: loaded at startup, then refreshed on a timer, even while the window is in the background. */
export function useMrsToReview() {
  const hasToken = useHasToken();
  return useQuery({
    queryKey: ["mrs-to-review"],
    queryFn: api.mrsToReview,
    enabled: hasToken,
    staleTime: REVIEW_REFRESH_MS,
    refetchInterval: REVIEW_REFRESH_MS,
    refetchIntervalInBackground: true,
  });
}

/** My MRs: loaded at startup and when refreshed by hand. */
export function useMyMrs() {
  const hasToken = useHasToken();
  return useQuery({
    queryKey: ["my-mrs"],
    queryFn: api.myMergeRequests,
    enabled: hasToken,
    staleTime: Infinity,
  });
}

/** My MRs, merged and closed section: loaded at startup and when refreshed by hand. */
export function useMyFinishedMrs() {
  const hasToken = useHasToken();
  return useQuery({
    queryKey: ["my-finished-mrs", FINISHED_WINDOW_DAYS],
    queryFn: () => api.myFinishedMergeRequests(FINISHED_WINDOW_DAYS),
    enabled: hasToken,
    staleTime: Infinity,
  });
}

/** Send an OS notification for each merge request that appears after the first load. */
export function useNewMrNotifications(mrs: OpenMr[] | undefined) {
  const seen = useRef<Set<string> | null>(null);
  useEffect(() => {
    if (!mrs) return;
    const previous = seen.current;
    seen.current = new Set(mrs.map(mrKey));
    if (!previous) return;
    const fresh = mrs.filter((mr) => !previous.has(mrKey(mr)));
    if (fresh.length > 0) void notifyNew(fresh);
  }, [mrs]);
}

function useHasToken(): boolean {
  const token = useQuery({ queryKey: ["token"], queryFn: api.tokenStatus });
  return !!token.data && token.data !== "none";
}

function mrKey(mr: OpenMr): string {
  return `${mr.project_id}!${mr.iid}`;
}

async function notifyNew(fresh: OpenMr[]) {
  try {
    let granted = await isPermissionGranted();
    if (!granted) granted = (await requestPermission()) === "granted";
    if (!granted) return;
    if (fresh.length <= MAX_INDIVIDUAL_NOTIFICATIONS) {
      for (const mr of fresh) {
        sendNotification({
          title: "New MR to review",
          body: `${mr.title}\n@${mr.author} · ${mr.project}!${mr.iid}`,
        });
      }
    } else {
      sendNotification({
        title: `${fresh.length} new MRs to review`,
        body: fresh
          .slice(0, MAX_INDIVIDUAL_NOTIFICATIONS)
          .map((mr) => mr.title)
          .join("\n"),
      });
    }
  } catch (e) {
    console.error("Notification failed", e);
  }
}
