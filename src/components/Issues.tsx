import { useState, type HTMLAttributes } from "react";
import { createPortal } from "react-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  DndContext,
  KeyboardSensor,
  PointerSensor,
  DragOverlay,
  closestCenter,
  pointerWithin,
  useDroppable,
  useSensor,
  useSensors,
  type Active,
  type CollisionDetection,
  type DragEndEvent,
  type DragMoveEvent,
  type DragStartEvent,
  type Over,
} from "@dnd-kit/core";
import {
  SortableContext,
  arrayMove,
  sortableKeyboardCoordinates,
  useSortable,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import {
  api,
  errMsg,
  type GroupIssue,
  type MilestoneIssues,
  type MilestoneList,
} from "../api";
import { formatClock } from "../time";
import { Link } from "./Link";

const COLLAPSED_KEY = "issues.collapsedMilestones";
const QUERY_KEY = ["milestone-issues"];

/** Issues to work, grouped by open group milestone: assigned to the user or unassigned. */
export function Issues() {
  const qc = useQueryClient();
  const token = useQuery({ queryKey: ["token"], queryFn: api.tokenStatus });
  const hasToken = !!token.data && token.data !== "none";
  const list = useQuery({
    queryKey: QUERY_KEY,
    queryFn: api.milestoneIssues,
    enabled: hasToken,
    staleTime: 5 * 60_000,
  });
  const [collapsed, setCollapsed] = useCollapsed();

  // Update the cached list at once so the dragged issue stays where it was dropped.
  const saveOrder = useMutation({
    mutationFn: (v: { milestoneId: number; keys: string[] }) =>
      api.setIssueOrder(v.milestoneId, v.keys),
    onMutate: (v) => {
      qc.setQueryData<MilestoneList>(QUERY_KEY, (old) =>
        old && {
          ...old,
          milestones: old.milestones.map((s) =>
            s.milestone.id === v.milestoneId ? withOrder(s, v.keys) : s,
          ),
        },
      );
    },
    onError: () => qc.invalidateQueries({ queryKey: QUERY_KEY }),
  });

  return (
    <section>
      <div className="toolbar">
        <span className="spacer" />
        {list.dataUpdatedAt > 0 && (
          <span className="muted">
            {list.isFetching ? "Updating…" : `Updated ${formatClock(list.dataUpdatedAt)}`}
          </span>
        )}
        <button
          onClick={() => qc.invalidateQueries({ queryKey: QUERY_KEY })}
          disabled={!hasToken || list.isFetching}
        >
          Refresh
        </button>
      </div>

      {token.data === "none" && (
        <p className="muted">A GitLab token is needed. Add one in Settings.</p>
      )}
      {list.isError && <p className="error">{errMsg(list.error)}</p>}
      {saveOrder.isError && <p className="error">{errMsg(saveOrder.error)}</p>}
      {list.data?.milestones.length === 0 && (
        <p className="muted">No open milestones.</p>
      )}
      {list.data?.milestones.map((m) => (
        <MilestoneSection
          key={m.milestone.id}
          section={m}
          open={!collapsed.has(m.milestone.id)}
          onToggle={(open) => setCollapsed(m.milestone.id, !open)}
          onReorder={(keys) =>
            saveOrder.mutate({ milestoneId: m.milestone.id, keys })
          }
        />
      ))}
    </section>
  );
}

function MilestoneSection({
  section,
  open,
  onToggle,
  onReorder,
}: {
  section: MilestoneIssues;
  open: boolean;
  onToggle: (open: boolean) => void;
  /** Called with the new ranked issue keys after a drag. */
  onReorder: (keys: string[]) => void;
}) {
  const { milestone, ordered, issues } = section;
  const total = ordered.length + issues.length;
  const [activeKey, setActiveKey] = useState<string | null>(null);
  /** Index in the ordered list where a dragged issue would land, shown as a line. */
  const [dropLine, setDropLine] = useState<number | null>(null);
  const activeIssue = [...ordered, ...issues].find((i) => issueKey(i) === activeKey);
  const orderedKeys = ordered.map(issueKey);
  const unorderedKeys = issues.map(issueKey);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  function onDragStart({ active }: DragStartEvent) {
    setActiveKey(String(active.id));
  }

  // Choose the list under the pointer, then the row nearest the dragged row within it. Matching
  // against list containers directly would pick a whole list whenever its center is nearer than
  // any row's center, which puts the drop at the end of the list.
  const collisionDetection: CollisionDetection = (args) => {
    const isList = (id: string | number) => id === ORDERED || id === UNORDERED;
    const under = pointerWithin(args).find((c) => isList(c.id));
    const group = under && (under.id === ORDERED ? orderedKeys : unorderedKeys);
    const rows = args.droppableContainers.filter((d) =>
      group ? group.includes(String(d.id)) : !isList(d.id),
    );
    if (rows.length === 0) return under ? [under] : closestCenter(args);
    return closestCenter({ ...args, droppableContainers: rows });
  };

  /** Work out what dropping `active` on `over` would do: the new ranking, if it changes, and the
   * position in the ordered list at which to draw the drop line. */
  function resolveDrop(
    active: Active,
    over: Over | null,
  ): { keys: string[] | null; line: number | null } {
    const none = { keys: null, line: null };
    if (!over) return none;
    const key = String(active.id);
    const overId = String(over.id);
    const fromOrdered = orderedKeys.includes(key);
    const overIsContainer = overId === ORDERED || overId === UNORDERED;
    const toOrdered = overIsContainer ? overId === ORDERED : orderedKeys.includes(overId);

    // The unordered list keeps GitLab's order, so moving within it changes nothing.
    if (!fromOrdered && !toOrdered) return none;

    if (fromOrdered && toOrdered) {
      const from = orderedKeys.indexOf(key);
      const to = overIsContainer ? orderedKeys.length - 1 : orderedKeys.indexOf(overId);
      return from === to ? none : { keys: arrayMove(orderedKeys, from, to), line: null };
    }
    if (fromOrdered) {
      return { keys: orderedKeys.filter((k) => k !== key), line: null };
    }
    // Moving into the ordered list: insert before the issue dropped on, or after it when the
    // dragged row sits below its middle.
    let index = orderedKeys.length;
    if (!overIsContainer) {
      index = orderedKeys.indexOf(overId);
      const moved = active.rect.current.translated;
      if (moved && moved.top > over.rect.top + over.rect.height / 2) index += 1;
    }
    const next = [...orderedKeys];
    next.splice(index, 0, key);
    return { keys: next, line: index };
  }

  function onDragMove({ active, over }: DragMoveEvent) {
    setDropLine(resolveDrop(active, over).line);
  }

  function onDragEnd({ active, over }: DragEndEvent) {
    const { keys } = resolveDrop(active, over);
    clearDrag();
    if (keys) onReorder(keys);
  }

  function clearDrag() {
    setActiveKey(null);
    setDropLine(null);
  }

  return (
    <details
      className="milestone"
      open={open}
      onToggle={(e) => onToggle(e.currentTarget.open)}
    >
      <summary>
        <span className="milestone-title">{milestone.title}</span>
        <span className="tab-count">{total}</span>
        {milestone.due_date && (
          <span className="muted">due {milestone.due_date}</span>
        )}
      </summary>
      {total === 0 && <p className="muted">No issues to work.</p>}
      {total > 0 && (
        <DndContext
          sensors={sensors}
          collisionDetection={collisionDetection}
          onDragStart={onDragStart}
          onDragMove={onDragMove}
          onDragEnd={onDragEnd}
          onDragCancel={clearDrag}
        >
          <DropList
            id={ORDERED}
            label="Ordered"
            keys={orderedKeys}
            empty="Drag issues here to put them in the order you want to work them."
          >
            {ordered.map((issue, i) => [
              dropLine === i && <li key="drop-line" className="drop-line" />,
              <IssueRow key={issueKey(issue)} issue={issue} rank={i + 1} />,
            ])}
            {dropLine === ordered.length && ordered.length > 0 && (
              <li key="drop-line" className="drop-line" />
            )}
          </DropList>
          <DropList
            id={UNORDERED}
            label="Unordered"
            keys={unorderedKeys}
            empty="No unordered issues."
          >
            {issues.map((issue) => (
              <IssueRow key={issueKey(issue)} issue={issue} />
            ))}
          </DropList>
          {/* Rendered in the body so the dragged row stays visible outside its own list. */}
          {createPortal(
            <DragOverlay>
              {activeIssue && (
                <ul className="mr-list">
                  <li className="dragging">
                    <IssueRowBody
                      issue={activeIssue}
                      rank={orderedKeys.indexOf(issueKey(activeIssue)) + 1 || undefined}
                    />
                  </li>
                </ul>
              )}
            </DragOverlay>,
            document.body,
          )}
        </DndContext>
      )}
    </details>
  );
}

const ORDERED = "ordered";
const UNORDERED = "unordered";

/** Labeled drop target holding a sortable list of issue rows. */
function DropList({
  id,
  label,
  keys,
  empty,
  children,
}: {
  id: string;
  label: string;
  keys: string[];
  empty: string;
  children: React.ReactNode;
}) {
  const { setNodeRef, isOver } = useDroppable({ id });
  return (
    <div ref={setNodeRef} className={isOver ? "drop-list over" : "drop-list"}>
      <div className="list-label">{label}</div>
      <SortableContext
        items={keys}
        // The unordered list keeps GitLab's order, so its rows do not make room for a drag.
        strategy={id === ORDERED ? verticalListSortingStrategy : () => null}
      >
        <ul className="mr-list">{children}</ul>
      </SortableContext>
      {keys.length === 0 && <p className="muted drop-empty">{empty}</p>}
    </div>
  );
}

function IssueRow({ issue, rank }: { issue: GroupIssue; rank?: number }) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } =
    useSortable({ id: issueKey(issue) });
  return (
    <li
      ref={setNodeRef}
      className={isDragging ? "drag-source" : undefined}
      style={{ transform: CSS.Transform.toString(transform), transition }}
    >
      <IssueRowBody issue={issue} rank={rank} handle={{ ...attributes, ...listeners }} />
    </li>
  );
}

/** Contents of an issue row; `handle` carries the drag listeners for the grip. */
function IssueRowBody({
  issue,
  rank,
  handle,
}: {
  issue: GroupIssue;
  rank?: number;
  handle?: HTMLAttributes<HTMLSpanElement>;
}) {
  return (
    <>
      <div className="mr-lead">
        {rank != null && <span className="rank">{rank}</span>}
        <div className="mr-main">
          <Link href={issue.url} className="issue-link" title={issue.title}>
            {issue.title}
          </Link>
          <span className="muted">
            {issue.project}#{issue.iid}
          </span>
        </div>
      </div>
      <div className="mr-meta">
        {issue.labels.map((label) => (
          <span key={label} className="badge">
            {label}
          </span>
        ))}
        <span className="muted assignee">
          {issue.assignees.length > 0 ? issue.assignees.join(", ") : "Unassigned"}
        </span>
      </div>
      <span className="drag-handle" title="Drag to reorder" {...handle}>
        ⋮⋮
      </span>
    </>
  );
}

/** Return the stable reference `project#iid` of an issue. */
function issueKey(issue: GroupIssue): string {
  return `${issue.project}#${issue.iid}`;
}

/** Return the section with `keys` ranked and the rest unranked in GitLab's order. */
function withOrder(section: MilestoneIssues, keys: string[]): MilestoneIssues {
  const all = [...section.ordered, ...section.issues];
  const byKey = new Map(all.map((i) => [issueKey(i), i]));
  const ordered = keys.flatMap((k) => byKey.get(k) ?? []);
  const ranked = new Set(keys);
  const issues = all
    .filter((i) => !ranked.has(issueKey(i)))
    .sort((a, b) => a.position - b.position);
  return { ...section, ordered, issues };
}

/** Collapsed milestone ids, remembered in local storage. */
function useCollapsed(): [Set<number>, (id: number, collapsed: boolean) => void] {
  const [ids, setIds] = useState<Set<number>>(() => {
    try {
      return new Set<number>(JSON.parse(localStorage.getItem(COLLAPSED_KEY) ?? "[]"));
    } catch {
      return new Set();
    }
  });
  const set = (id: number, collapsed: boolean) => {
    const next = new Set(ids);
    if (collapsed) next.add(id);
    else next.delete(id);
    setIds(next);
    try {
      localStorage.setItem(COLLAPSED_KEY, JSON.stringify([...next]));
    } catch {
      // Storage unavailable: the state still works for this session.
    }
  };
  return [ids, set];
}
