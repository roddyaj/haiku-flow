import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errMsg, type Config } from "../api";
import { TextInput } from "./TextInput";

interface Props {
  initial: Config;
  submitLabel: string;
  /** Show the scan depth and issue regex fields. */
  advanced?: boolean;
}

/** Form for repo roots, GitLab host, and scan options. */
export function ConfigForm({ initial, submitLabel, advanced }: Props) {
  const qc = useQueryClient();
  const [config, setConfig] = useState(initial);
  const [saved, setSaved] = useState(false);

  const save = useMutation({
    mutationFn: () => api.saveConfig(config),
    onSuccess: () => {
      setSaved(true);
      return qc.invalidateQueries();
    },
  });

  const edit = (patch: Partial<Config>) => {
    setSaved(false);
    setConfig({ ...config, ...patch });
  };

  async function addFolders() {
    const picked = await open({
      directory: true,
      multiple: true,
      title: "Choose folders that contain your git repos",
    });
    if (!picked) return;
    const folders = Array.isArray(picked) ? picked : [picked];
    edit({ roots: [...new Set([...config.roots, ...folders])] });
  }

  return (
    <form
      className="form"
      onSubmit={(e) => {
        e.preventDefault();
        save.mutate();
      }}
    >
      <fieldset>
        <legend>Repo folders</legend>
        {config.roots.length === 0 && (
          <p className="muted">No folders yet. Add one that contains your repos.</p>
        )}
        <ul className="roots">
          {config.roots.map((root) => (
            <li key={root}>
              <code>{root}</code>
              <button
                type="button"
                className="link"
                onClick={() =>
                  edit({ roots: config.roots.filter((r) => r !== root) })
                }
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
        <button type="button" onClick={addFolders}>
          Add folder…
        </button>
      </fieldset>

      <label>
        GitLab host
        <TextInput
          value={config.host}
          onChange={(e) => edit({ host: e.target.value })}
          placeholder="https://gitlab.com"
        />
        <span className="hint">The server only, without a group or path.</span>
      </label>

      <label>
        GitLab group
        <TextInput
          value={config.group}
          onChange={(e) => edit({ group: e.target.value })}
          placeholder="my-group"
        />
        <span className="hint">
          The group whose merge requests the MRs to Review tab lists, including
          subgroups.
        </span>
      </label>

      <label>
        GitLab username
        <TextInput
          value={config.gitlab_user}
          onChange={(e) => edit({ gitlab_user: e.target.value })}
          placeholder="Token’s own user"
        />
        <span className="hint">
          Your merge requests, and the review list's “not by me”. Needed when
          the token belongs to a service account.
        </span>
      </label>

      {advanced && (
        <>
          <label>
            Scan depth
            <input
              type="number"
              min={1}
              max={10}
              value={config.scan_depth}
              onChange={(e) => edit({ scan_depth: Number(e.target.value) || 1 })}
            />
            <span className="hint">
              1 finds repos that are direct children of a folder.
            </span>
          </label>
          <label>
            Issue regex
            <TextInput
              value={config.issue_regex}
              onChange={(e) => edit({ issue_regex: e.target.value })}
            />
            <span className="hint">
              Matched against the branch name; group 1 is the issue number.
            </span>
          </label>
          <label>
            In-progress label
            <TextInput
              value={config.doing_label}
              onChange={(e) => edit({ doing_label: e.target.value })}
              placeholder="Doing"
            />
            <span className="hint">
              Open issues with no merge request and no label containing these
              words (ignoring case and icons) get a “Not in progress” warning.
              Leave empty to turn this off.
            </span>
          </label>
          <label>
            Ready-to-test label
            <TextInput
              value={config.ready_label}
              onChange={(e) => edit({ ready_label: e.target.value })}
              placeholder="Ready to Test"
            />
            <span className="hint">
              Open issues that have a merge request but no label containing
              these words get a “Not ready to test” warning. Leave empty to turn
              this off.
            </span>
          </label>
          <label>
            On-hold label
            <TextInput
              value={config.hold_label}
              onChange={(e) => edit({ hold_label: e.target.value })}
              placeholder="On Hold"
            />
            <span className="hint">
              Merge requests with a label containing these words (ignoring case
              and icons) are left out of MRs to Review. Leave empty to keep
              them.
            </span>
          </label>
        </>
      )}

      <div className="actions">
        <button
          type="submit"
          className="primary"
          disabled={save.isPending || config.roots.length === 0}
        >
          {submitLabel}
        </button>
        {saved && <span className="muted">Saved</span>}
        {save.isError && <span className="error">{errMsg(save.error)}</span>}
      </div>
    </form>
  );
}
