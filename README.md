# haiku-flow

A local desktop app for your own git and GitLab workflow. One list shows every
local repo, its branch, whether it is out of sync or has local changes, and the
GitLab issue and merge request (MR) it relates to. Tabs list your open and
recently finished MRs and the MRs waiting for your review.

GitLab access is read-only. Nothing is written to GitLab; links open in your
browser.

## Prerequisites

- [Rust](https://rustup.rs) (`rustup`) and Node 20+
- `git` on your `PATH`
- macOS: Xcode Command Line Tools. Other platforms: see the
  [Tauri prerequisites](https://tauri.app/start/prerequisites/)

## Run

```bash
npm install
npm run tauri dev
```

Build an app bundle with `npm run tauri build`. Run the backend tests with
`cargo test --manifest-path src-tauri/Cargo.toml`.

## First run

With no config, the app shows a setup screen: pick one or more folders that
contain your repos, and set your GitLab host. Change these later in Settings.

## What it shows

- **Branch** of each repo, found as a direct child of a root (scan depth is
  configurable).
- **↑n / ↓n**: commits ahead of / behind the branch's upstream.
- **↓n main**: commits behind `origin/<default branch>`.
- **● n**: changed, staged, untracked, or deleted files.
- **✓**: in sync and clean.
- **Issue**: parsed from a branch like `123-fix-thing`, or entered by hand with
  “+ Issue” (remembered per repo and branch). With a token, the title is shown.
- **MR**: merge requests for the issue, with state (open, draft, merged,
  closed). Only MRs whose title starts with `#<issue> ` or whose description
  contains `Closes #<issue>` are shown; a merely linked MR is not.
- **Fetch** and **Fetch all** update local refs only. Nothing fetches on its
  own.
- **Hide** removes a repo from the list; “Show hidden” brings it back.
- **Issues** tab has a collapsible section for each open milestone of the
  GitLab `group` (soonest due first), listing its open issues that are assigned
  to you or unassigned and not already in progress or ready to test (no
  `doing_label` or `ready_label`), with
  labels and assignees. Needs a token and the
  `group` setting; collapsed sections are remembered. It loads when opened and
  on Refresh. Drag issues by their grip into a milestone's Ordered list to rank
  what to work next, and reorder or drag them back out; the rest stay Unordered.
  The ranking is saved locally in `state.json` and is never sent to GitLab.
- **My MRs** tab lists your merge requests across GitLab, newest update first:
  Pending (open) and Complete (merged or closed, updated in the last 7 days),
  with approvals (`approved/required`) and time since the last update.
  It uses the token's own user, or `gitlab_user` from Settings; a service
  account token needs `gitlab_user` set. Needs a token. It loads at startup and
  on Refresh.
- Tab headers show a count badge for MRs to Review and My MRs.
- **MRs to Review** tab lists open, non-draft merge requests in the GitLab
  `group` (subgroups included) that you did not author and that have no label
  matching `hold_label` (default “On Hold”, matched like the in-progress
  label). Needs a token and the `group` setting; “not by me” uses the same
  username as My MRs. It loads at startup and refreshes every 5 minutes, even
  in the background, and sends an OS notification when a new merge request
  appears (not for ones already listed at startup).
- **⚠ Not in progress** appears next to an open issue that has no merge request
  and no label matching `doing_label` (default “Doing”).
- **⚠ Not ready to test** appears next to an open issue that has a merge request
  but no label matching `ready_label` (default “Ready to Test”). An issue
  already labeled ready to test is never flagged as not in progress, and closed
  merge requests do not count. Labels are matched ignoring case, icons, and
  punctuation, so “🛠️ Doing” matches. Both need a token.

## GitLab token

Create a personal or project access token with the `read_api` scope. The app
finds it in this order:

1. `GITLAB_TOKEN` in the app's environment.
2. `GITLAB_TOKEN` exported by your login shell (`$SHELL -lic …`), so apps
   launched from Finder or the Dock still see values from `.zshrc`.
3. The system keychain, where Settings can save one.

Settings shows which source is in use. The token is never written to the config
file or logs, and is only sent to the configured GitLab host. Without a token
the app still shows git status and issue links, but not titles or MRs.

## Files

Config and state live outside the repo, in the app config directory (on macOS,
`~/Library/Application Support/dev.haikuflow.app/`):

- `config.toml`: roots, host, scan depth, issue regex, in-progress label, GitLab
  username, hold label, group. See
  [`config.example.toml`](config.example.toml).
- `state.json`: hidden repos, manual issue entries, and your issue ranking.

## License

See [LICENSE](LICENSE).
