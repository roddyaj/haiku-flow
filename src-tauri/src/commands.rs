use crate::{
    git::{self, RepoStatus, StatusContext},
    gitlab::{self, Approvals, MilestoneIssues, MrInfo, OpenMr},
    scan,
    store::{self, Config, State},
    token::{TokenSource, Tokens},
};
use regex::Regex;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::async_runtime::spawn_blocking;

/// Shared app state managed by Tauri.
pub struct AppState {
    dir: PathBuf,
    config: Mutex<Option<Config>>,
    state: Mutex<State>,
    tokens: Arc<Tokens>,
}

impl AppState {
    /// Load config and state from `dir`.
    pub fn load(dir: PathBuf, tokens: Arc<Tokens>) -> Self {
        Self {
            config: Mutex::new(store::load_config(&dir)),
            state: Mutex::new(store::load_state(&dir)),
            dir,
            tokens,
        }
    }

    /// Apply `change` to the state and persist it.
    fn update_state<T>(&self, change: impl FnOnce(&mut State) -> T) -> Result<T, String> {
        let mut state = self.state.lock().unwrap();
        let result = change(&mut state);
        store::save_state(&self.dir, &state).map_err(|e| format!("Saving state: {e}"))?;
        Ok(result)
    }

    fn config(&self) -> Option<Config> {
        self.config.lock().unwrap().clone()
    }
}

/// Repo found by a scan.
#[derive(Serialize)]
pub struct RepoEntry {
    path: String,
    name: String,
    hidden: bool,
}

/// GitLab details for one issue.
#[derive(Serialize)]
pub struct IssueDetails {
    title: String,
    state: String,
    url: String,
    mrs: Vec<MrInfo>,
    /// Workflow warnings: not in progress, or not ready to test.
    readiness: gitlab::Readiness,
}

/// Open merge requests relevant to one GitLab user.
#[derive(Serialize)]
pub struct MrList {
    username: String,
    mrs: Vec<OpenMr>,
}

#[tauri::command]
pub fn get_config(app: tauri::State<'_, AppState>) -> Option<Config> {
    app.config()
}

#[tauri::command]
pub fn default_config() -> Config {
    Config::default()
}

#[tauri::command]
pub fn save_config(app: tauri::State<'_, AppState>, config: Config) -> Result<(), String> {
    let config = validate(config)?;
    store::save_config(&app.dir, &config).map_err(|e| format!("Saving config: {e}"))?;
    *app.config.lock().unwrap() = Some(config);
    Ok(())
}

#[tauri::command]
pub async fn token_status(app: tauri::State<'_, AppState>) -> Result<TokenSource, String> {
    resolve_token(&app).await.map(|(_, source)| source)
}

#[tauri::command]
pub async fn save_token(
    app: tauri::State<'_, AppState>,
    token: String,
) -> Result<TokenSource, String> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("Token is empty".to_string());
    }
    let tokens = app.tokens.clone();
    spawn_blocking(move || tokens.save(&token))
        .await
        .map_err(|e| e.to_string())??;
    resolve_token(&app).await.map(|(_, source)| source)
}

#[tauri::command]
pub async fn clear_token(app: tauri::State<'_, AppState>) -> Result<TokenSource, String> {
    let tokens = app.tokens.clone();
    spawn_blocking(move || tokens.clear())
        .await
        .map_err(|e| e.to_string())??;
    resolve_token(&app).await.map(|(_, source)| source)
}

#[tauri::command]
pub async fn list_repos(app: tauri::State<'_, AppState>) -> Result<Vec<RepoEntry>, String> {
    let Some(config) = app.config() else {
        return Ok(Vec::new());
    };
    let paths = spawn_blocking(move || scan::find_repos(&config.roots, config.scan_depth))
        .await
        .map_err(|e| e.to_string())?;
    let state = app.state.lock().unwrap();
    Ok(paths
        .into_iter()
        .map(|p| {
            let path = p.to_string_lossy().into_owned();
            RepoEntry {
                name: p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                hidden: state.is_hidden(&path),
                path,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn repo_status(
    app: tauri::State<'_, AppState>,
    path: String,
) -> Result<RepoStatus, String> {
    let config = app.config().ok_or("Not configured")?;
    let state = app.state.lock().unwrap().clone();
    spawn_blocking(move || {
        let ctx = StatusContext {
            host: &config.host,
            issue_regex: &config.issue_regex,
            manual_issue: &|branch| state.manual_issue(&path, branch),
        };
        git::status(Path::new(&path), &ctx)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_repo(path: String) -> Result<(), String> {
    spawn_blocking(move || git::fetch(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_changes(path: String) -> Result<Vec<git::Change>, String> {
    spawn_blocking(move || git::changes(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_branches(path: String) -> Result<git::BranchList, String> {
    spawn_blocking(move || git::list_branches(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn checkout_branch(
    path: String,
    name: String,
    kind: git::CheckoutKind,
) -> Result<(), String> {
    spawn_blocking(move || git::checkout(Path::new(&path), &name, kind))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn pull_repo(path: String) -> Result<(), String> {
    spawn_blocking(move || git::pull(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_hidden(
    app: tauri::State<'_, AppState>,
    path: String,
    hidden: bool,
) -> Result<(), String> {
    app.update_state(|s| s.set_hidden(&path, hidden))
}

#[tauri::command]
pub fn set_manual_issue(
    app: tauri::State<'_, AppState>,
    path: String,
    branch: String,
    issue: Option<u64>,
) -> Result<(), String> {
    app.update_state(|s| s.set_manual_issue(&path, &branch, issue))
}

#[tauri::command]
pub async fn issue_details(
    app: tauri::State<'_, AppState>,
    project: String,
    iid: u64,
) -> Result<IssueDetails, String> {
    let config = app.config().ok_or("Not configured")?;
    let (token, _) = resolve_token(&app).await?;
    let token = token.ok_or("No GitLab token")?;
    let client = gitlab::Client::new(&config.host, &token)?;
    let issue = client.issue(&project, iid).await?;
    // Without the merge requests the warnings cannot be judged, so a failed look-up shows none.
    let mrs = client.merge_requests(&project, iid).await.ok();
    let readiness = gitlab::readiness(
        &issue.state,
        &issue.labels,
        mrs.as_deref(),
        &config.doing_label,
        &config.ready_label,
    );
    Ok(IssueDetails {
        title: issue.title,
        state: issue.state,
        url: issue.url,
        mrs: mrs.unwrap_or_default(),
        readiness,
    })
}

#[tauri::command]
pub async fn my_merge_requests(app: tauri::State<'_, AppState>) -> Result<MrList, String> {
    let (config, client) = gitlab_client(&app).await?;
    let username = gitlab_user(&client, &config).await?;
    let mrs = client
        .author_merge_requests(&username, "opened", None)
        .await?;
    Ok(MrList { username, mrs })
}

/// List the user's merged or closed merge requests last updated within the past `days` days.
#[tauri::command]
pub async fn my_finished_merge_requests(
    app: tauri::State<'_, AppState>,
    days: u32,
) -> Result<MrList, String> {
    let (config, client) = gitlab_client(&app).await?;
    let username = gitlab_user(&client, &config).await?;
    let since = (chrono::Utc::now() - chrono::Duration::days(i64::from(days)))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let mut mrs = client
        .author_merge_requests(&username, "all", Some(&since))
        .await?;
    mrs.retain(|mr| mr.state != "opened");
    Ok(MrList { username, mrs })
}

/// List open merge requests in the configured group that are ready for the user to review.
#[tauri::command]
pub async fn mrs_to_review(app: tauri::State<'_, AppState>) -> Result<MrList, String> {
    let (config, client) = gitlab_client(&app).await?;
    if config.group.is_empty() {
        return Err("Set a GitLab group in Settings.".to_string());
    }
    let username = gitlab_user(&client, &config).await?;
    let mrs = client.group_open_merge_requests(&config.group).await?;
    let mrs = gitlab::reviewable(mrs, &username, &config.hold_label);
    Ok(MrList { username, mrs })
}

/// Open issues per open group milestone.
#[derive(Serialize)]
pub struct MilestoneList {
    username: String,
    milestones: Vec<MilestoneIssues>,
}

/// List each open milestone of the configured group with its open issues that are assigned to
/// the user or unassigned.
#[tauri::command]
pub async fn milestone_issues(app: tauri::State<'_, AppState>) -> Result<MilestoneList, String> {
    let (config, client) = gitlab_client(&app).await?;
    if config.group.is_empty() {
        return Err("Set a GitLab group in Settings.".to_string());
    }
    let username = gitlab_user(&client, &config).await?;
    let milestones = client.active_milestones(&config.group).await?;
    let mut issues = client
        .milestone_issues(&config.group, ("assignee_username", &username))
        .await?;
    issues.extend(
        client
            .milestone_issues(&config.group, ("assignee_id", "None"))
            .await?,
    );
    // Issues already in progress or waiting for testing are not candidates to work next.
    let issues = gitlab::without_label(issues, &config.doing_label);
    let mut issues = gitlab::without_label(issues, &config.ready_label);
    for (position, issue) in issues.iter_mut().enumerate() {
        issue.position = position;
    }
    let orders = app.state.lock().unwrap().issue_order.clone();
    let milestones = gitlab::group_by_milestone(milestones, issues, &orders);
    let listed = gitlab::listed_keys(&milestones);
    // Pruning is best effort; a failed save must not hide the issues.
    let _ = app.update_state(|s| s.prune_issue_order(&listed));
    Ok(MilestoneList {
        username,
        milestones,
    })
}

/// Save the user's ranking of a milestone's issues, as `project#iid` entries.
#[tauri::command]
pub fn set_issue_order(
    app: tauri::State<'_, AppState>,
    milestone_id: u64,
    issues: Vec<String>,
) -> Result<(), String> {
    app.update_state(|s| s.set_issue_order(milestone_id, issues))
}

#[tauri::command]
pub async fn mr_approvals(
    app: tauri::State<'_, AppState>,
    project_id: u64,
    iid: u64,
) -> Result<Approvals, String> {
    let config = app.config().ok_or("Not configured")?;
    let (token, _) = resolve_token(&app).await?;
    let token = token.ok_or("No GitLab token")?;
    gitlab::Client::new(&config.host, &token)?
        .approvals(project_id, iid)
        .await
}

/// Resolve the token off the async runtime, since the first lookup runs a login shell.
async fn resolve_token(app: &AppState) -> Result<(Option<String>, TokenSource), String> {
    let tokens = app.tokens.clone();
    spawn_blocking(move || tokens.resolve())
        .await
        .map_err(|e| e.to_string())
}

/// Return the config and a GitLab client built from the current token.
async fn gitlab_client(app: &AppState) -> Result<(Config, gitlab::Client), String> {
    let config = app.config().ok_or("Not configured")?;
    let (token, _) = resolve_token(app).await?;
    let token = token.ok_or("No GitLab token")?;
    let client = gitlab::Client::new(&config.host, &token)?;
    Ok((config, client))
}

/// Return the configured GitLab username, or the token's own user when none is set.
async fn gitlab_user(client: &gitlab::Client, config: &Config) -> Result<String, String> {
    match config.gitlab_user.trim() {
        "" => client.current_user().await,
        name => Ok(name.to_string()),
    }
}

/// Normalize a config and reject invalid values.
fn validate(mut config: Config) -> Result<Config, String> {
    config.roots.retain(|r| !r.trim().is_empty());
    config.roots.dedup();
    config.host = config.host.trim().trim_end_matches('/').to_string();
    config.gitlab_user = config.gitlab_user.trim().trim_start_matches('@').to_string();
    config.hold_label = config.hold_label.trim().to_string();
    config.ready_label = config.ready_label.trim().to_string();
    config.group = config.group.trim().trim_matches('/').to_string();
    let host_path = match config.host.split_once("://") {
        Some(("https" | "http", rest)) => rest,
        _ => return Err("Host must start with https:// or http://".to_string()),
    };
    if host_path.contains('/') {
        return Err("Host must not include a path. Put the group in the GitLab group field.".to_string());
    }
    if config.scan_depth == 0 {
        return Err("Scan depth must be at least 1".to_string());
    }
    let re = Regex::new(&config.issue_regex).map_err(|e| format!("Issue regex: {e}"))?;
    if re.captures_len() < 2 {
        return Err("Issue regex needs a capture group for the number".to_string());
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config {
            roots: vec!["/a".into(), "  ".into()],
            ..Config::default()
        }
    }

    #[test]
    fn validate_cleans_and_accepts_defaults() {
        let c = validate(Config {
            host: " https://gitlab.com/ ".into(),
            ..config()
        })
        .unwrap();
        assert_eq!(c.roots, ["/a"]);
        assert_eq!(c.host, "https://gitlab.com");
        let g = validate(Config {
            group: " /my-group/sub/ ".into(),
            ..config()
        })
        .unwrap();
        assert_eq!(g.group, "my-group/sub");
    }

    #[test]
    fn validate_rejects_bad_values() {
        let bad_host = Config {
            host: "gitlab.com".into(),
            ..config()
        };
        assert!(validate(bad_host).is_err());
        let host_with_group = Config {
            host: "https://gitlab.com/my-group".into(),
            ..config()
        };
        assert!(validate(host_with_group).unwrap_err().contains("group"));
        let zero_depth = Config {
            scan_depth: 0,
            ..config()
        };
        assert!(validate(zero_depth).is_err());
        let bad_regex = Config {
            issue_regex: "(".into(),
            ..config()
        };
        assert!(validate(bad_regex).is_err());
        let no_group = Config {
            issue_regex: r"^\d+-".into(),
            ..config()
        };
        assert!(validate(no_group).is_err());
    }
}
