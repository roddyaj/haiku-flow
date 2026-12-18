use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};

pub const DEFAULT_HOST: &str = "https://gitlab.com";
pub const DEFAULT_ISSUE_REGEX: &str = r"^(\d+)-";
pub const DEFAULT_DOING_LABEL: &str = "Doing";
pub const DEFAULT_READY_LABEL: &str = "Ready to Test";
pub const DEFAULT_HOLD_LABEL: &str = "On Hold";

const CONFIG_FILE: &str = "config.toml";
const STATE_FILE: &str = "state.json";

/// User settings, persisted as TOML.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// Absolute folders scanned for repos.
    pub roots: Vec<String>,
    /// GitLab base URL, for example `https://gitlab.com`.
    pub host: String,
    /// Directory levels below each root searched for repos.
    pub scan_depth: u32,
    /// Regex whose first group captures the issue number from a branch name.
    pub issue_regex: String,
    /// Words that identify the "in progress" label; matched ignoring case, icons, and punctuation.
    /// Empty disables the not-in-progress warning on open issues.
    pub doing_label: String,
    /// Words identifying the "ready to test" label, matched like `doing_label`. Empty disables
    /// the not-ready-to-test warning.
    pub ready_label: String,
    /// GitLab username whose merge requests the My MRs tab lists. Empty uses the token's own user.
    pub gitlab_user: String,
    /// Words identifying the "on hold" label; merge requests with it are left out of the review
    /// list. Matched ignoring case, icons, and punctuation. Empty keeps them.
    pub hold_label: String,
    /// GitLab group whose open merge requests the MRs to Review tab lists, subgroups included.
    pub group: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            host: DEFAULT_HOST.to_string(),
            scan_depth: 1,
            issue_regex: DEFAULT_ISSUE_REGEX.to_string(),
            doing_label: DEFAULT_DOING_LABEL.to_string(),
            ready_label: DEFAULT_READY_LABEL.to_string(),
            gitlab_user: String::new(),
            hold_label: DEFAULT_HOLD_LABEL.to_string(),
            group: String::new(),
        }
    }
}

/// Issue number entered by hand for one branch of one repo.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ManualIssue {
    pub repo: String,
    pub branch: String,
    pub iid: u64,
}

/// Local state, persisted as JSON.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct State {
    /// Absolute paths of repos hidden from the list.
    pub hidden: Vec<String>,
    pub manual_issues: Vec<ManualIssue>,
    /// Issues the user ranked per milestone id, first to work first. Entries are `project#iid`.
    pub issue_order: BTreeMap<u64, Vec<String>>,
}

impl State {
    /// Report whether the repo is hidden.
    pub fn is_hidden(&self, path: &str) -> bool {
        self.hidden.iter().any(|p| p == path)
    }

    /// Hide or unhide a repo.
    pub fn set_hidden(&mut self, path: &str, hidden: bool) {
        self.hidden.retain(|p| p != path);
        if hidden {
            self.hidden.push(path.to_string());
        }
    }

    /// Set the ranked issues of a milestone; an empty list clears it.
    pub fn set_issue_order(&mut self, milestone_id: u64, issues: Vec<String>) {
        if issues.is_empty() {
            self.issue_order.remove(&milestone_id);
        } else {
            self.issue_order.insert(milestone_id, issues);
        }
    }

    /// Drop ranked issues that are no longer listed, and lists of milestones that are gone.
    /// `listed` maps each open milestone id to the issues currently shown for it. Return whether
    /// anything changed.
    pub fn prune_issue_order(&mut self, listed: &BTreeMap<u64, Vec<String>>) -> bool {
        let before = self.issue_order.clone();
        self.issue_order.retain(|id, issues| match listed.get(id) {
            Some(present) => {
                let present: HashSet<&String> = present.iter().collect();
                issues.retain(|i| present.contains(i));
                !issues.is_empty()
            }
            None => false,
        });
        self.issue_order != before
    }

    /// Return the hand-entered issue for a repo branch.
    pub fn manual_issue(&self, repo: &str, branch: &str) -> Option<u64> {
        self.manual_issues
            .iter()
            .find(|m| m.repo == repo && m.branch == branch)
            .map(|m| m.iid)
    }

    /// Set or clear the hand-entered issue for a repo branch.
    pub fn set_manual_issue(&mut self, repo: &str, branch: &str, iid: Option<u64>) {
        self.manual_issues
            .retain(|m| !(m.repo == repo && m.branch == branch));
        if let Some(iid) = iid {
            self.manual_issues.push(ManualIssue {
                repo: repo.to_string(),
                branch: branch.to_string(),
                iid,
            });
        }
    }
}

/// Load the config, or `None` when it has never been saved.
pub fn load_config(dir: &Path) -> Option<Config> {
    let text = fs::read_to_string(dir.join(CONFIG_FILE)).ok()?;
    toml::from_str(&text).ok()
}

/// Write the config atomically.
pub fn save_config(dir: &Path, config: &Config) -> io::Result<()> {
    let text = toml::to_string_pretty(config).map_err(io::Error::other)?;
    write_atomic(&dir.join(CONFIG_FILE), text.as_bytes())
}

/// Load the state, or the default when missing or unreadable.
pub fn load_state(dir: &Path) -> State {
    fs::read_to_string(dir.join(STATE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Write the state atomically.
pub fn save_state(dir: &Path, state: &State) -> io::Result<()> {
    let text = serde_json::to_string_pretty(state).map_err(io::Error::other)?;
    write_atomic(&dir.join(STATE_FILE), text.as_bytes())
}

/// Write via a temp file and rename so a crash never leaves a partial file.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp: PathBuf = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_toggles() {
        let mut s = State::default();
        s.set_hidden("/a", true);
        s.set_hidden("/a", true);
        assert_eq!(s.hidden.len(), 1);
        assert!(s.is_hidden("/a"));
        s.set_hidden("/a", false);
        assert!(!s.is_hidden("/a"));
    }

    #[test]
    fn issue_order_sets_clears_and_prunes() {
        let mut s = State::default();
        s.set_issue_order(1, vec!["g/p#1".into(), "g/p#2".into(), "g/p#3".into()]);
        s.set_issue_order(2, vec!["g/p#9".into()]);
        s.set_issue_order(3, vec!["g/p#7".into()]);
        s.set_issue_order(3, vec![]);
        assert!(!s.issue_order.contains_key(&3));

        // Milestone 2 is gone; issue 2 of milestone 1 is no longer listed.
        let listed = BTreeMap::from([(1, vec!["g/p#3".to_string(), "g/p#1".to_string()])]);
        assert!(s.prune_issue_order(&listed));
        assert_eq!(s.issue_order, BTreeMap::from([(1, vec!["g/p#1".to_string(), "g/p#3".to_string()])]));
        assert!(!s.prune_issue_order(&listed));
    }

    #[test]
    fn manual_issue_is_per_branch() {
        let mut s = State::default();
        s.set_manual_issue("/a", "main", Some(5));
        s.set_manual_issue("/a", "dev", Some(6));
        s.set_manual_issue("/a", "main", Some(7));
        assert_eq!(s.manual_issue("/a", "main"), Some(7));
        assert_eq!(s.manual_issue("/a", "dev"), Some(6));
        s.set_manual_issue("/a", "main", None);
        assert_eq!(s.manual_issue("/a", "main"), None);
    }

    #[test]
    fn config_round_trips_and_defaults_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_config(dir.path()).is_none());
        let cfg = Config {
            roots: vec!["/x".into()],
            ..Config::default()
        };
        save_config(dir.path(), &cfg).unwrap();
        assert_eq!(load_config(dir.path()), Some(cfg));
        fs::write(dir.path().join(CONFIG_FILE), "roots = [\"/y\"]").unwrap();
        let loaded = load_config(dir.path()).unwrap();
        assert_eq!(loaded.host, DEFAULT_HOST);
        assert_eq!(loaded.scan_depth, 1);
    }

    #[test]
    fn state_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_state(dir.path()), State::default());
        let mut s = State::default();
        s.set_hidden("/a", true);
        save_state(dir.path(), &s).unwrap();
        assert_eq!(load_state(dir.path()), s);
    }
}
