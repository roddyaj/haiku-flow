use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::Duration};

/// Read-only GitLab REST client bound to one host and token.
pub struct Client {
    http: reqwest::Client,
    api: String,
    token: String,
}

/// Issue fields shown in the UI.
#[derive(Clone, Debug, Serialize)]
pub struct IssueInfo {
    pub title: String,
    /// GitLab state, `opened` or `closed`.
    pub state: String,
    pub url: String,
    pub labels: Vec<String>,
}

/// Merge request fields shown in the UI.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MrInfo {
    pub iid: u64,
    pub title: String,
    /// One of `open`, `draft`, `merged`, `closed`.
    pub state: String,
    pub url: String,
}

/// Open merge request authored by the user.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct OpenMr {
    /// Project path, for example `group/project`.
    pub project: String,
    pub project_id: u64,
    pub iid: u64,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub source_branch: String,
    /// GitLab state: `opened`, `closed`, `merged`, or `locked`.
    pub state: String,
    /// Username of the author.
    pub author: String,
    pub labels: Vec<String>,
    /// ISO 8601 timestamp of the last update.
    pub updated_at: String,
}

/// Approval progress of a merge request.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Approvals {
    pub approved: usize,
    /// Users who approved.
    pub approvers: Vec<Approver>,
    /// Approvals the project requires; `None` when no rule applies.
    pub required: Option<u32>,
}

/// User who approved a merge request.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Approver {
    pub name: String,
    pub username: String,
}

#[derive(Deserialize)]
struct RawApproval {
    user: Approver,
}

/// Open group milestone.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Milestone {
    pub id: u64,
    pub title: String,
    /// Due date as `YYYY-MM-DD`.
    pub due_date: Option<String>,
    pub url: String,
}

/// Open issue shown under a milestone.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GroupIssue {
    /// Project path, for example `group/project`.
    pub project: String,
    pub iid: u64,
    pub title: String,
    pub url: String,
    pub labels: Vec<String>,
    /// Display names of the assignees; empty when unassigned.
    pub assignees: Vec<String>,
    pub milestone_id: Option<u64>,
    /// Index in GitLab's listing, so the unranked order can be restored.
    pub position: usize,
}

/// Milestone with the issues to work in it.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MilestoneIssues {
    pub milestone: Milestone,
    /// Issues the user ranked, first to work first.
    pub ordered: Vec<GroupIssue>,
    /// Remaining issues in GitLab's order.
    pub issues: Vec<GroupIssue>,
}

impl GroupIssue {
    /// Return the stable reference `project#iid`.
    pub fn key(&self) -> String {
        format!("{}#{}", self.project, self.iid)
    }
}

#[derive(Deserialize)]
struct RawMilestone {
    id: u64,
    title: String,
    #[serde(default)]
    due_date: Option<String>,
    web_url: String,
}

#[derive(Deserialize)]
struct RawGroupIssue {
    iid: u64,
    title: String,
    web_url: String,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    assignees: Vec<RawAssignee>,
    milestone: Option<RawMilestoneRef>,
    references: RawReferences,
}

#[derive(Deserialize)]
struct RawAssignee {
    name: String,
}

#[derive(Deserialize)]
struct RawMilestoneRef {
    id: u64,
}

#[derive(Deserialize)]
struct RawUser {
    username: String,
    #[serde(default)]
    bot: bool,
}

#[derive(Deserialize)]
struct RawOpenMr {
    iid: u64,
    project_id: u64,
    title: String,
    web_url: String,
    #[serde(default)]
    draft: bool,
    source_branch: String,
    updated_at: String,
    state: String,
    author: RawAuthor,
    #[serde(default)]
    labels: Vec<String>,
    references: RawReferences,
}

#[derive(Deserialize)]
struct RawAuthor {
    username: String,
}

#[derive(Deserialize)]
struct RawReferences {
    /// Fully qualified reference, such as `group/project!12`.
    full: String,
}

#[derive(Deserialize)]
struct RawApprovals {
    #[serde(default)]
    approved_by: Vec<RawApproval>,
    #[serde(default)]
    approvals_required: Option<u32>,
}

#[derive(Deserialize)]
struct RawIssue {
    title: String,
    state: String,
    web_url: String,
    #[serde(default)]
    labels: Vec<String>,
}

#[derive(Deserialize)]
struct RawMr {
    iid: u64,
    title: String,
    state: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    description: Option<String>,
    web_url: String,
}

impl Client {
    /// Build a client for the GitLab base URL.
    pub fn new(host: &str, token: &str) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("haiku-flow")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            http,
            api: format!("{}/api/v4", host.trim().trim_end_matches('/')),
            token: token.to_string(),
        })
    }

    /// Fetch an issue.
    pub async fn issue(&self, project: &str, iid: u64) -> Result<IssueInfo, String> {
        let raw: RawIssue = self
            .get(&format!("{}/issues/{iid}", self.project_url(project)), &[])
            .await?;
        Ok(IssueInfo {
            title: raw.title,
            state: raw.state,
            url: raw.web_url,
            labels: raw.labels,
        })
    }

    /// Fetch merge requests for an issue: those GitLab relates to it plus a search for `#<iid>`,
    /// keeping only those whose title starts with `#<iid> ` or whose description has `Closes #<iid>`.
    pub async fn merge_requests(&self, project: &str, iid: u64) -> Result<Vec<MrInfo>, String> {
        let base = self.project_url(project);
        let related: Result<Vec<RawMr>, String> = self
            .get(
                &format!("{base}/issues/{iid}/related_merge_requests"),
                &[("per_page", "100")],
            )
            .await;
        let search: Result<Vec<RawMr>, String> = self
            .get(
                &format!("{base}/merge_requests"),
                &[("search", &format!("#{iid}")), ("per_page", "100")],
            )
            .await;
        if let (Err(e), Err(_)) = (&related, &search) {
            return Err(e.clone());
        }
        let mut candidates = related.unwrap_or_default();
        candidates.extend(search.unwrap_or_default());
        Ok(select_mrs(candidates, iid))
    }

    /// Return the username of the token's own user. Fails for a service account, which is not a
    /// person whose merge requests are worth listing.
    pub async fn current_user(&self) -> Result<String, String> {
        let user: RawUser = self.get(&format!("{}/user", self.api), &[]).await?;
        if user.bot {
            return Err(format!(
                "The token belongs to the service account “{}”. Set your GitLab username in Settings.",
                user.username
            ));
        }
        Ok(user.username)
    }

    /// Fetch merge requests authored by `username` in `state` (`opened`, `closed`, `merged`, or `all`), most
    /// recently updated first. `updated_after` is an ISO 8601 timestamp that limits the results.
    pub async fn author_merge_requests(
        &self,
        username: &str,
        state: &str,
        updated_after: Option<&str>,
    ) -> Result<Vec<OpenMr>, String> {
        let mut query = vec![
            ("scope", "all"),
            ("state", state),
            ("author_username", username),
            ("order_by", "updated_at"),
            ("sort", "desc"),
            ("per_page", "100"),
        ];
        if let Some(after) = updated_after {
            query.push(("updated_after", after));
        }
        let raw: Vec<RawOpenMr> = self
            .get(&format!("{}/merge_requests", self.api), &query)
            .await?;
        Ok(raw.into_iter().map(to_open_mr).collect())
    }

    /// Fetch the open merge requests of a group and its subgroups, most recently updated first.
    pub async fn group_open_merge_requests(&self, group: &str) -> Result<Vec<OpenMr>, String> {
        let raw: Vec<RawOpenMr> = self
            .get(
                &format!(
                    "{}/groups/{}/merge_requests",
                    self.api,
                    group.replace('/', "%2F")
                ),
                &[
                    ("state", "opened"),
                    ("include_subgroups", "true"),
                    ("order_by", "updated_at"),
                    ("sort", "desc"),
                    ("per_page", "100"),
                ],
            )
            .await?;
        Ok(raw.into_iter().map(to_open_mr).collect())
    }

    /// Fetch the group's open milestones.
    pub async fn active_milestones(&self, group: &str) -> Result<Vec<Milestone>, String> {
        let raw: Vec<RawMilestone> = self
            .get(
                &format!("{}/milestones", self.group_url(group)),
                &[("state", "active"), ("per_page", "100")],
            )
            .await?;
        Ok(raw
            .into_iter()
            .map(|m| Milestone {
                id: m.id,
                title: m.title,
                due_date: m.due_date.filter(|d| !d.is_empty()),
                url: m.web_url,
            })
            .collect())
    }

    /// Fetch the group's open issues that have a milestone and match `filter`, following pages.
    pub async fn milestone_issues(
        &self,
        group: &str,
        filter: (&str, &str),
    ) -> Result<Vec<GroupIssue>, String> {
        const PER_PAGE: usize = 100;
        const MAX_PAGES: usize = 10;
        let url = format!("{}/issues", self.group_url(group));
        let mut issues = Vec::new();
        for page in 1..=MAX_PAGES {
            let page = page.to_string();
            let raw: Vec<RawGroupIssue> = self
                .get(
                    &url,
                    &[
                        ("state", "opened"),
                        ("milestone", "Any"),
                        ("per_page", &PER_PAGE.to_string()),
                        ("page", &page),
                        filter,
                    ],
                )
                .await?;
            let last = raw.len() < PER_PAGE;
            issues.extend(raw.into_iter().map(to_group_issue));
            if last {
                break;
            }
        }
        Ok(issues)
    }

    /// Fetch the approval progress of a merge request.
    pub async fn approvals(&self, project_id: u64, iid: u64) -> Result<Approvals, String> {
        let raw: RawApprovals = self
            .get(
                &format!(
                    "{}/projects/{project_id}/merge_requests/{iid}/approvals",
                    self.api
                ),
                &[],
            )
            .await?;
        Ok(Approvals {
            approved: raw.approved_by.len(),
            approvers: raw.approved_by.into_iter().map(|a| a.user).collect(),
            required: raw.approvals_required.filter(|n| *n > 0),
        })
    }

    /// Return the API URL of a group, with `/` in the path escaped.
    fn group_url(&self, group: &str) -> String {
        format!("{}/groups/{}", self.api, group.replace('/', "%2F"))
    }

    /// Return the API URL of a project, with `/` in the path escaped.
    fn project_url(&self, project: &str) -> String {
        format!("{}/projects/{}", self.api, project.replace('/', "%2F"))
    }

    /// Send an authenticated GET and decode the JSON body.
    async fn get<T: for<'de> Deserialize<'de>>(
        &self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<T, String> {
        let resp = self
            .http
            .get(url)
            .header("PRIVATE-TOKEN", &self.token)
            .query(query)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("GitLab returned {status}"));
        }
        resp.json().await.map_err(|e| e.without_url().to_string())
    }
}

/// Map GitLab's merge request state and draft flag to the UI state.
pub fn mr_state(state: &str, draft: bool) -> &'static str {
    match state {
        "merged" => "merged",
        "closed" | "locked" => "closed",
        _ if draft => "draft",
        _ => "open",
    }
}

/// Report whether a label name contains all the words of `wanted`, ignoring case, icons, and
/// punctuation. An empty `wanted` matches nothing.
pub fn label_matches(label: &str, wanted: &str) -> bool {
    let wanted = words(wanted);
    let label = words(label);
    !wanted.is_empty() && wanted.iter().all(|w| label.contains(w))
}

/// Split into lowercase alphanumeric words; emoji, variation selectors, and punctuation separate words.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Keep merge requests that belong to the issue, deduplicated and ordered by number.
fn select_mrs(candidates: Vec<RawMr>, iid: u64) -> Vec<MrInfo> {
    let mut selected = BTreeMap::new();
    for mr in candidates {
        if mr_references_issue(&mr.title, mr.description.as_deref().unwrap_or(""), iid) {
            selected.entry(mr.iid).or_insert_with(|| to_mr_info(mr));
        }
    }
    selected.into_values().collect()
}

/// Report whether the title starts with `#<iid>` (then whitespace or end),
/// or the description contains `Closes #<iid>`.
fn mr_references_issue(title: &str, description: &str, iid: u64) -> bool {
    let title_re = Regex::new(&format!(r"^#{iid}(?:\s|$)")).expect("valid regex");
    let closes_re = Regex::new(&format!(r"(?i)\bcloses\s+#{iid}\b")).expect("valid regex");
    title_re.is_match(title.trim_start()) || closes_re.is_match(description)
}

fn to_group_issue(raw: RawGroupIssue) -> GroupIssue {
    let project = raw
        .references
        .full
        .rsplit_once('#')
        .map_or(raw.references.full.as_str(), |(path, _)| path)
        .to_string();
    GroupIssue {
        project,
        iid: raw.iid,
        title: raw.title,
        url: raw.web_url,
        labels: raw.labels,
        assignees: raw.assignees.into_iter().map(|a| a.name).collect(),
        milestone_id: raw.milestone.map(|m| m.id),
        position: 0,
    }
}

/// Workflow warnings for an open issue.
#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq)]
pub struct Readiness {
    /// No merge request yet, and the issue is not marked in progress.
    pub not_in_progress: bool,
    /// Has a merge request, but the issue is not marked ready to test.
    pub not_ready_to_test: bool,
}

/// Work out which workflow warnings apply to an issue. A closed issue, or a failed look-up of its
/// merge requests (`mrs` is `None`), gets none. Closed merge requests do not count; an issue
/// already labeled ready to test is never flagged as not in progress. An empty label turns its
/// warning off.
pub fn readiness(
    state: &str,
    labels: &[String],
    mrs: Option<&[MrInfo]>,
    doing_label: &str,
    ready_label: &str,
) -> Readiness {
    let Some(mrs) = mrs else {
        return Readiness::default();
    };
    if state != "opened" {
        return Readiness::default();
    }
    let has = |wanted: &str| labels.iter().any(|l| label_matches(l, wanted));
    let ready = has(ready_label);
    if mrs.iter().any(|m| m.state != "closed") {
        Readiness {
            not_ready_to_test: !words(ready_label).is_empty() && !ready,
            ..Readiness::default()
        }
    } else {
        Readiness {
            not_in_progress: !words(doing_label).is_empty() && !has(doing_label) && !ready,
            ..Readiness::default()
        }
    }
}

/// Drop issues that carry a label matching `label`. An empty `label` drops nothing.
pub fn without_label(issues: Vec<GroupIssue>, label: &str) -> Vec<GroupIssue> {
    issues
        .into_iter()
        .filter(|i| !i.labels.iter().any(|l| label_matches(l, label)))
        .collect()
}

/// Place issues under their milestones, ordered by due date (undated last) then title. Each
/// milestone's issues are split by its ranking in `orders`; unranked issues keep their given
/// order, and issues of other milestones are dropped.
pub fn group_by_milestone(
    mut milestones: Vec<Milestone>,
    issues: Vec<GroupIssue>,
    orders: &BTreeMap<u64, Vec<String>>,
) -> Vec<MilestoneIssues> {
    milestones.sort_by(|a, b| {
        a.due_date
            .is_none()
            .cmp(&b.due_date.is_none())
            .then_with(|| a.due_date.cmp(&b.due_date))
            .then_with(|| a.title.cmp(&b.title))
    });
    milestones
        .into_iter()
        .map(|milestone| {
            let mine: Vec<GroupIssue> = issues
                .iter()
                .filter(|i| i.milestone_id == Some(milestone.id))
                .cloned()
                .collect();
            let no_order = Vec::new();
            let (ordered, issues) =
                split_ordered(mine, orders.get(&milestone.id).unwrap_or(&no_order));
            MilestoneIssues {
                milestone,
                ordered,
                issues,
            }
        })
        .collect()
}

/// Split issues into those named in `order` (in that order, skipping unknown or repeated
/// entries) and the rest (in their given order).
fn split_ordered(issues: Vec<GroupIssue>, order: &[String]) -> (Vec<GroupIssue>, Vec<GroupIssue>) {
    let mut remaining = issues;
    let mut ordered = Vec::new();
    for key in order {
        if let Some(pos) = remaining.iter().position(|i| &i.key() == key) {
            ordered.push(remaining.remove(pos));
        }
    }
    (ordered, remaining)
}

/// Return every listed issue's key per milestone id, ranked or not.
pub fn listed_keys(sections: &[MilestoneIssues]) -> BTreeMap<u64, Vec<String>> {
    sections
        .iter()
        .map(|s| {
            let keys = s.ordered.iter().chain(&s.issues).map(GroupIssue::key).collect();
            (s.milestone.id, keys)
        })
        .collect()
}

fn to_open_mr(raw: RawOpenMr) -> OpenMr {
    let project = raw
        .references
        .full
        .rsplit_once('!')
        .map_or(raw.references.full.as_str(), |(path, _)| path)
        .to_string();
    OpenMr {
        project,
        project_id: raw.project_id,
        iid: raw.iid,
        title: raw.title,
        url: raw.web_url,
        draft: raw.draft,
        source_branch: raw.source_branch,
        state: raw.state,
        author: raw.author.username,
        labels: raw.labels,
        updated_at: raw.updated_at,
    }
}

/// Keep merge requests that are ready for someone else to review: not a draft, not authored by
/// `me`, and without a label matching `hold_label`.
pub fn reviewable(mrs: Vec<OpenMr>, me: &str, hold_label: &str) -> Vec<OpenMr> {
    mrs.into_iter()
        .filter(|mr| {
            !mr.draft
                && !mr.author.eq_ignore_ascii_case(me)
                && !mr.labels.iter().any(|l| label_matches(l, hold_label))
        })
        .collect()
}

fn to_mr_info(raw: RawMr) -> MrInfo {
    MrInfo {
        iid: raw.iid,
        title: raw.title,
        state: mr_state(&raw.state, raw.draft).to_string(),
        url: raw.web_url,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mr_state_mapping() {
        assert_eq!(mr_state("opened", false), "open");
        assert_eq!(mr_state("opened", true), "draft");
        assert_eq!(mr_state("merged", true), "merged");
        assert_eq!(mr_state("closed", false), "closed");
        assert_eq!(mr_state("locked", false), "closed");
    }

    #[test]
    fn project_url_escapes_slashes() {
        let c = Client::new("https://gitlab.com/", "t").unwrap();
        assert_eq!(
            c.project_url("group/sub/proj"),
            "https://gitlab.com/api/v4/projects/group%2Fsub%2Fproj"
        );
    }

    fn raw(iid: u64, title: &str, description: Option<&str>) -> RawMr {
        RawMr {
            iid,
            title: title.into(),
            state: "opened".into(),
            draft: false,
            description: description.map(str::to_string),
            web_url: format!("https://x/y/-/merge_requests/{iid}"),
        }
    }

    #[test]
    fn open_mr_parses_project_from_reference() {
        let raw: RawOpenMr = serde_json::from_str(
            r##"{"iid":944,"project_id":7,"title":"#1 Fix","web_url":"https://x/y","draft":true,
                "source_branch":"1-fix","state":"opened","updated_at":"2026-11-20T10:00:00.000Z",
                "author":{"username":"zed"},"labels":["🧪 Ready"],
                "references":{"short":"!944","relative":"!944","full":"grp/sub/proj!944"}}"##,
        )
        .unwrap();
        let mr = to_open_mr(raw);
        assert_eq!(mr.project, "grp/sub/proj");
        assert_eq!((mr.iid, mr.project_id, mr.draft), (944, 7, true));
        assert_eq!((mr.author.as_str(), mr.labels.len()), ("zed", 1));
    }

    fn milestone(id: u64, title: &str, due: Option<&str>) -> Milestone {
        Milestone {
            id,
            title: title.into(),
            due_date: due.map(str::to_string),
            url: String::new(),
        }
    }

    fn group_issue(iid: u64, milestone_id: u64) -> GroupIssue {
        GroupIssue {
            project: "g/p".into(),
            iid,
            title: String::new(),
            url: String::new(),
            labels: vec![],
            assignees: vec![],
            milestone_id: Some(milestone_id),
            position: 0,
        }
    }

    #[test]
    fn group_issue_parses_project_and_assignees() {
        let raw: RawGroupIssue = serde_json::from_str(
            r##"{"iid":12,"title":"T","web_url":"https://x/y","labels":["a"],
                "assignees":[{"name":"Amy Lee","username":"amy"}],"milestone":{"id":5},
                "references":{"full":"grp/sub/proj#12"}}"##,
        )
        .unwrap();
        let issue = to_group_issue(raw);
        assert_eq!(issue.project, "grp/sub/proj");
        assert_eq!(issue.assignees, ["Amy Lee"]);
        assert_eq!(issue.milestone_id, Some(5));
    }

    #[test]
    fn milestones_sort_by_due_date_with_undated_last_and_collect_issues() {
        let sections = group_by_milestone(
            vec![
                milestone(1, "Undated", None),
                milestone(2, "Later", Some("2027-09-29")),
                milestone(3, "Sooner", Some("2027-01-01")),
            ],
            vec![group_issue(10, 3), group_issue(11, 2), group_issue(12, 3), group_issue(13, 99)],
            &BTreeMap::new(),
        );
        let titles: Vec<&str> = sections.iter().map(|s| s.milestone.title.as_str()).collect();
        assert_eq!(titles, ["Sooner", "Later", "Undated"]);
        let iids: Vec<u64> = sections[0].issues.iter().map(|i| i.iid).collect();
        assert_eq!(iids, [10, 12]);
        assert!(sections[2].issues.is_empty());
    }

    fn mr(state: &str) -> MrInfo {
        MrInfo {
            iid: 1,
            title: String::new(),
            state: state.into(),
            url: String::new(),
        }
    }

    #[test]
    fn readiness_depends_on_merge_requests_and_labels() {
        let labels = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let r = |state: &str, l: &[&str], mrs: Option<&[MrInfo]>| {
            readiness(state, &labels(l), mrs, "Doing", "Ready to Test")
        };
        let none: &[MrInfo] = &[];
        // No MR: flagged unless in progress or already ready.
        assert!(r("opened", &[], Some(none)).not_in_progress);
        assert!(!r("opened", &["🛠️ Doing"], Some(none)).not_in_progress);
        assert!(!r("opened", &["🧪 Ready to Test"], Some(none)).not_in_progress);
        // MR present (open, draft, or merged): in-progress no longer matters.
        for state in ["open", "draft", "merged"] {
            let with_mr = [mr(state)];
            assert_eq!(
                r("opened", &["🛠️ Doing"], Some(&with_mr)),
                Readiness { not_in_progress: false, not_ready_to_test: true }
            );
            assert_eq!(r("opened", &[], Some(&with_mr)).not_in_progress, false);
            assert!(!r("opened", &["🧪 Ready to Test"], Some(&with_mr)).not_ready_to_test);
        }
        // A closed MR does not count as an MR.
        assert!(r("opened", &[], Some(&[mr("closed")])).not_in_progress);
        // Closed issue, or MRs unknown: no warnings.
        assert_eq!(r("closed", &[], Some(none)), Readiness::default());
        assert_eq!(r("opened", &[], None), Readiness::default());
        // Empty labels turn the warnings off.
        assert_eq!(
            readiness("opened", &[], Some(none), "", "Ready to Test"),
            Readiness::default()
        );
        assert_eq!(
            readiness("opened", &[], Some(&[mr("open")]), "Doing", ""),
            Readiness::default()
        );
    }

    #[test]
    fn without_label_drops_matching_issues_only() {
        let mut doing = group_issue(1, 1);
        doing.labels = vec!["🛠️ Doing".into()];
        let mut other = group_issue(2, 1);
        other.labels = vec!["Bug".into()];
        let kept = without_label(vec![doing.clone(), other.clone()], "Doing");
        assert_eq!(kept, [other.clone()]);
        assert_eq!(without_label(vec![doing, other], "").len(), 2);
    }

    #[test]
    fn ranked_issues_come_first_in_rank_order_and_the_rest_keep_order() {
        let orders = BTreeMap::from([(
            3,
            vec!["g/p#12".to_string(), "g/p#99".to_string(), "g/p#10".to_string(), "g/p#12".to_string()],
        )]);
        let sections = group_by_milestone(
            vec![milestone(3, "M", None)],
            vec![group_issue(10, 3), group_issue(11, 3), group_issue(12, 3), group_issue(14, 3)],
            &orders,
        );
        let ordered: Vec<u64> = sections[0].ordered.iter().map(|i| i.iid).collect();
        let rest: Vec<u64> = sections[0].issues.iter().map(|i| i.iid).collect();
        assert_eq!(ordered, [12, 10]);
        assert_eq!(rest, [11, 14]);
        assert_eq!(listed_keys(&sections)[&3].len(), 4);
    }

    fn open_mr(iid: u64, author: &str, draft: bool, labels: &[&str]) -> OpenMr {
        OpenMr {
            project: "g/p".into(),
            project_id: 1,
            iid,
            title: String::new(),
            url: String::new(),
            draft,
            source_branch: String::new(),
            state: "opened".into(),
            author: author.into(),
            labels: labels.iter().map(|l| l.to_string()).collect(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn reviewable_skips_drafts_own_and_on_hold() {
        let mrs = vec![
            open_mr(1, "zed", false, &["Ready"]),
            open_mr(2, "zed", true, &[]),
            open_mr(3, "Me", false, &[]),
            open_mr(4, "zed", false, &["⏸️ On Hold"]),
            open_mr(5, "amy", false, &[]),
        ];
        let iids: Vec<u64> = reviewable(mrs.clone(), "me", "On Hold")
            .iter()
            .map(|m| m.iid)
            .collect();
        assert_eq!(iids, [1, 5]);
        // An empty hold label keeps held merge requests.
        assert_eq!(reviewable(mrs, "me", "").len(), 3);
    }

    #[test]
    fn approvals_response_counts_approvers() {
        let raw: RawApprovals = serde_json::from_str(
            r#"{"approvals_required":2,"approved_by":[
                {"user":{"id":1,"name":"Amy Lee","username":"amy"}},
                {"user":{"id":2,"name":"Bo Chen","username":"bo"}}]}"#,
        )
        .unwrap();
        assert_eq!(raw.approved_by.len(), 2);
        assert_eq!(raw.approved_by[0].user.username, "amy");
        assert_eq!(raw.approvals_required, Some(2));
        let none: RawApprovals = serde_json::from_str("{}").unwrap();
        assert!(none.approved_by.is_empty());
    }

    #[test]
    fn label_matching_ignores_icons_case_and_punctuation() {
        assert!(label_matches("🛠️ Doing", "Doing"));
        assert!(label_matches("Doing", "doing"));
        assert!(label_matches("doing 🔧", "🛠️ Doing"));
        assert!(label_matches("status::doing", "Doing"));
        assert!(label_matches("In Progress", "in progress"));
        assert!(!label_matches("Undoing", "Doing"));
        assert!(!label_matches("Done", "Doing"));
        assert!(!label_matches("Doing", ""));
        assert!(!label_matches("Doing", "🛠️"));
    }

    #[test]
    fn mr_matches_title_prefix_or_closes_line() {
        assert!(mr_references_issue("#1319 Fix the thing", "", 1319));
        assert!(mr_references_issue("#1319", "", 1319));
        assert!(mr_references_issue("Unrelated title", "Details\n\nCloses #1319", 1319));
        assert!(mr_references_issue("x", "closes #1319.", 1319));
    }

    #[test]
    fn mr_rejects_other_issues_and_mere_mentions() {
        assert!(!mr_references_issue("#13190 Other", "", 1319));
        assert!(!mr_references_issue("Fix #1319", "", 1319));
        assert!(!mr_references_issue("x", "Closes #13190", 1319));
        assert!(!mr_references_issue("x", "Related to #1319", 1319));
        assert!(!mr_references_issue("x", "Closes #1328", 1319));
        assert!(!mr_references_issue("x", "Does not close #1319", 1319));
    }

    #[test]
    fn select_mrs_filters_dedupes_and_sorts() {
        let picked = select_mrs(
            vec![
                raw(944, "Linked but unrelated", Some("See #1319")),
                raw(950, "#1319 Real fix", None),
                raw(948, "Other", Some("Closes #1319")),
                raw(950, "#1319 Real fix", None),
            ],
            1319,
        );
        let iids: Vec<_> = picked.iter().map(|m| m.iid).collect();
        assert_eq!(iids, [948, 950]);
    }

    #[test]
    fn raw_mr_decodes_without_draft_field() {
        let mr: RawMr = serde_json::from_str(
            r#"{"iid":3,"title":"t","state":"opened","web_url":"https://x/y/-/merge_requests/3"}"#,
        )
        .unwrap();
        assert_eq!(to_mr_info(mr).state, "open");
    }
}
