import { invoke } from "@tauri-apps/api/core";

export interface Config {
  roots: string[];
  host: string;
  scan_depth: number;
  issue_regex: string;
  /** Words identifying the in-progress label; empty disables the not-in-progress warning. */
  doing_label: string;
  /** Words identifying the ready-to-test label; empty disables that warning. */
  ready_label: string;
  /** GitLab username for the My MRs tab; empty uses the token's own user. */
  gitlab_user: string;
  /** Words identifying the on-hold label; empty keeps held merge requests in the review list. */
  hold_label: string;
  /** GitLab group (and subgroups) listed by MRs to Review. */
  group: string;
}

export type TokenSource = "env" | "shell" | "keychain" | "none";

export interface RepoEntry {
  path: string;
  name: string;
  hidden: boolean;
}

export interface IssueRef {
  iid: number;
  /** True when entered by hand rather than parsed from the branch name. */
  manual: boolean;
  url: string | null;
}

export interface RemoteInfo {
  project: string;
  web_base: string;
  /** True when the remote is on the configured host, so API calls are allowed. */
  api: boolean;
}

export interface RepoStatus {
  path: string;
  name: string;
  branch: string;
  detached: boolean;
  ahead: number | null;
  behind: number | null;
  default_branch: string;
  behind_main: number | null;
  dirty: number;
  remote: RemoteInfo | null;
  issue: IssueRef | null;
}

export interface Change {
  /** Two-letter porcelain status, index state then working-tree state. */
  code: string;
  path: string;
}

/** How a checkout treats the branch name. */
export type CheckoutKind = "local" | "remote" | "new";

export interface BranchList {
  local: string[];
  /** Remote-tracking branches as `remote/name`. */
  remote: string[];
}

export type MrState = "open" | "draft" | "merged" | "closed";

export interface MrInfo {
  iid: number;
  title: string;
  state: MrState;
  url: string;
}

export interface IssueDetails {
  title: string;
  state: string;
  url: string;
  mrs: MrInfo[];
  /** Workflow warnings for an open issue. */
  readiness: {
    /** No merge request yet and not marked in progress. */
    not_in_progress: boolean;
    /** Has a merge request but is not marked ready to test. */
    not_ready_to_test: boolean;
  };
}

export interface OpenMr {
  /** Project path, for example `group/project`. */
  project: string;
  project_id: number;
  iid: number;
  title: string;
  url: string;
  draft: boolean;
  source_branch: string;
  /** GitLab state: `opened`, `closed`, `merged`, or `locked`. */
  state: string;
  /** Username of the author. */
  author: string;
  labels: string[];
  /** ISO 8601 timestamp. */
  updated_at: string;
}

export interface MrList {
  username: string;
  mrs: OpenMr[];
}

export interface Milestone {
  id: number;
  title: string;
  /** Due date as `YYYY-MM-DD`. */
  due_date: string | null;
  url: string;
}

export interface GroupIssue {
  /** Project path, for example `group/project`. */
  project: string;
  iid: number;
  title: string;
  url: string;
  labels: string[];
  /** Display names; empty when unassigned. */
  assignees: string[];
  milestone_id: number | null;
  /** Index in GitLab's listing, to restore the unranked order. */
  position: number;
}

export interface MilestoneIssues {
  milestone: Milestone;
  /** Issues the user ranked, first to work first. */
  ordered: GroupIssue[];
  /** Remaining issues in GitLab's order. */
  issues: GroupIssue[];
}

export interface MilestoneList {
  username: string;
  milestones: MilestoneIssues[];
}

export interface Approver {
  name: string;
  username: string;
}

export interface Approvals {
  approved: number;
  approvers: Approver[];
  /** Approvals the project requires, or null when no rule applies. */
  required: number | null;
}

export const api = {
  getConfig: () => invoke<Config | null>("get_config"),
  defaultConfig: () => invoke<Config>("default_config"),
  saveConfig: (config: Config) => invoke<void>("save_config", { config }),
  tokenStatus: () => invoke<TokenSource>("token_status"),
  saveToken: (token: string) => invoke<TokenSource>("save_token", { token }),
  clearToken: () => invoke<TokenSource>("clear_token"),
  listRepos: () => invoke<RepoEntry[]>("list_repos"),
  repoStatus: (path: string) => invoke<RepoStatus>("repo_status", { path }),
  fetchRepo: (path: string) => invoke<void>("fetch_repo", { path }),
  listChanges: (path: string) => invoke<Change[]>("list_changes", { path }),
  listBranches: (path: string) => invoke<BranchList>("list_branches", { path }),
  checkoutBranch: (path: string, name: string, kind: CheckoutKind) =>
    invoke<void>("checkout_branch", { path, name, kind }),
  pullRepo: (path: string) => invoke<void>("pull_repo", { path }),
  setHidden: (path: string, hidden: boolean) =>
    invoke<void>("set_hidden", { path, hidden }),
  setManualIssue: (path: string, branch: string, issue: number | null) =>
    invoke<void>("set_manual_issue", { path, branch, issue }),
  issueDetails: (project: string, iid: number) =>
    invoke<IssueDetails>("issue_details", { project, iid }),
  myMergeRequests: () => invoke<MrList>("my_merge_requests"),
  myFinishedMergeRequests: (days: number) =>
    invoke<MrList>("my_finished_merge_requests", { days }),
  setIssueOrder: (milestoneId: number, issues: string[]) =>
    invoke<void>("set_issue_order", { milestoneId, issues }),
  milestoneIssues: () => invoke<MilestoneList>("milestone_issues"),
  mrsToReview: () => invoke<MrList>("mrs_to_review"),
  mrApprovals: (projectId: number, iid: number) =>
    invoke<Approvals>("mr_approvals", { projectId, iid }),
};

/** Convert a rejected invoke value into display text. */
export function errMsg(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}
