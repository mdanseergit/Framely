import { create } from "zustand";
import { applyBatch, cloneDoc } from "./ops.ts";
import type { Timeline, TimelineOp } from "./types.ts";

export const MAX_UNDO_HISTORY = 150;
export const MAX_UNDO_MEMORY_BYTES = 8 * 1024 * 1024; // 8 MB serialized undo cap

export interface HistoryEntry {
  label: string;
  ops: TimelineOp[];
  inverseOps: TimelineOp[];
  approxBytes: number;
}

export type SaveStatus = "idle" | "saving" | "saved" | "error";

export interface CommitConflict extends Error {
  status?: number;
  currentRevision?: number;
  serverTimeline?: Timeline;
}

export type CommitFn = (
  ops: TimelineOp[],
  expectedRevision: number,
  label: string
) => Promise<{ revision: number; timeline?: Timeline } | void>;

function trimHistoryToBudget(entries: HistoryEntry[]): HistoryEntry[] {
  const trimmed = entries.slice(-MAX_UNDO_HISTORY);
  let total = trimmed.reduce((s, e) => s + e.approxBytes, 0);
  while (trimmed.length > 1 && total > MAX_UNDO_MEMORY_BYTES) {
    const dropped = trimmed.shift()!;
    total -= dropped.approxBytes;
  }
  return trimmed;
}

/**
 * Pure conflict-rebase helper: when a commit hits 409 Conflict against a newer server timeline,
 * re-applies `pendingOps` sequentially onto a fresh clone of `serverDoc` and returns the
 * rebased document + newly valid `inverseOps` + server `expectedRevision` for immediate retry.
 */
export function rebaseOpsOntoServer(
  serverDoc: Timeline,
  pendingOps: TimelineOp[]
): {
  rebasedDoc: Timeline;
  inverseOps: TimelineOp[];
  acceptedOps: TimelineOp[];
  droppedOps: TimelineOp[];
  targetRevision: number;
} {
  const rebasedDoc = cloneDoc(serverDoc);
  const acceptedOps: TimelineOp[] = [];
  const droppedOps: TimelineOp[] = [];
  const inverseOps: TimelineOp[] = [];

  for (const op of pendingOps) {
    try {
      const applied = applyBatch(rebasedDoc, rebasedDoc.revision, [op]);
      acceptedOps.push(op);
      inverseOps.unshift(...applied.inverse_ops);
    } catch {
      droppedOps.push(op);
    }
  }

  return {
    rebasedDoc,
    inverseOps,
    acceptedOps,
    droppedOps,
    targetRevision: serverDoc.revision,
  };
}

interface TimelineStoreState {
  doc: Timeline | null;
  undoStack: HistoryEntry[];
  redoStack: HistoryEntry[];
  saveStatus: SaveStatus;
  lastError: string | null;
  selectedItemId: string | null;
  playheadUs: number;

  loadTimeline: (doc: Timeline) => void;
  setSelectedItemId: (id: string | null) => void;
  setPlayheadUs: (us: number) => void;
  setSaveStatus: (status: SaveStatus, error?: string | null) => void;
  dispatchBatch: (
    ops: TimelineOp[],
    label?: string,
    onCommit?: CommitFn,
    refetchLatest?: () => Promise<Timeline>
  ) => Promise<void>;
  undo: (onCommit?: CommitFn, refetchLatest?: () => Promise<Timeline>) => Promise<void>;
  redo: (onCommit?: CommitFn, refetchLatest?: () => Promise<Timeline>) => Promise<void>;
}

async function commitWithConflictRebase(
  ops: TimelineOp[],
  initialRev: number,
  label: string,
  onCommit: CommitFn,
  refetchLatest?: () => Promise<Timeline>
): Promise<{ finalDoc?: Timeline; inverseOps?: TimelineOp[]; revision?: number }> {
  try {
    const server = await onCommit(ops, initialRev, label);
    return {
      revision: server && typeof server.revision === "number" ? server.revision : undefined,
      finalDoc: server?.timeline,
    };
  } catch (err) {
    const conflict = err as CommitConflict;
    if (conflict && conflict.status === 409) {
      const serverDoc =
        conflict.serverTimeline ?? (refetchLatest ? await refetchLatest() : null);
      if (serverDoc) {
        const { rebasedDoc, inverseOps, acceptedOps, targetRevision } = rebaseOpsOntoServer(serverDoc, ops);
        if (acceptedOps.length === 0) {
          return { finalDoc: cloneDoc(serverDoc), inverseOps: [], revision: serverDoc.revision };
        }
        const retry = await onCommit(acceptedOps, targetRevision, label);
        const finalRev =
          retry && typeof retry.revision === "number" ? retry.revision : rebasedDoc.revision;
        rebasedDoc.revision = finalRev;
        return { finalDoc: retry?.timeline ?? rebasedDoc, inverseOps, revision: finalRev };
      }
    }
    throw err;
  }
}

export const useTimelineStore = create<TimelineStoreState>((set, get) => ({
  doc: null,
  undoStack: [],
  redoStack: [],
  saveStatus: "idle",
  lastError: null,
  selectedItemId: null,
  playheadUs: 0,

  loadTimeline: (doc) =>
    set({
      doc: cloneDoc(doc),
      undoStack: [],
      redoStack: [],
      saveStatus: "saved",
      lastError: null,
      selectedItemId: null,
      playheadUs: 0,
    }),

  setSelectedItemId: (id) => set({ selectedItemId: id }),
  setPlayheadUs: (us) => set({ playheadUs: Math.max(0, Math.round(us)) }),
  setSaveStatus: (saveStatus, error = null) => set({ saveStatus, lastError: error }),

  dispatchBatch: async (ops, label = "Edit timeline", onCommit, refetchLatest) => {
    const cur = get().doc;
    if (!cur || ops.length === 0) return;
    const expectedRev = cur.revision;
    const next = cloneDoc(cur);
    const applied = applyBatch(next, expectedRev, ops);
    const approxBytes = JSON.stringify(ops).length + JSON.stringify(applied.inverse_ops).length;

    const nextUndo = trimHistoryToBudget([
      ...get().undoStack,
      { label, ops, inverseOps: applied.inverse_ops, approxBytes },
    ]);
    set({
      doc: next,
      undoStack: nextUndo,
      redoStack: [],
      saveStatus: onCommit ? "saving" : "saved",
      lastError: null,
    });

    if (onCommit) {
      try {
        const res = await commitWithConflictRebase(
          ops,
          expectedRev,
          label,
          onCommit,
          refetchLatest
        );
        set((s) => {
          if (res.finalDoc) {
            const updatedStack = [...s.undoStack];
            if (res.inverseOps && updatedStack.length > 0) {
              updatedStack[updatedStack.length - 1] = {
                ...updatedStack[updatedStack.length - 1],
                inverseOps: res.inverseOps,
              };
            }
            return { doc: res.finalDoc, undoStack: updatedStack, saveStatus: "saved" };
          }
          if (s.doc && typeof res.revision === "number") {
            return { doc: { ...s.doc, revision: res.revision }, saveStatus: "saved" };
          }
          return { saveStatus: "saved" };
        });
      } catch (err) {
        set({
          doc: cur,
          undoStack: get().undoStack.slice(0, -1),
          saveStatus: "error",
          lastError: err instanceof Error ? err.message : "Failed to save revision",
        });
        throw err;
      }
    }
  },

  undo: async (onCommit, refetchLatest) => {
    const cur = get().doc;
    const stack = get().undoStack;
    if (!cur || stack.length === 0) return;
    const entry = stack[stack.length - 1];
    const expectedRev = cur.revision;
    const next = cloneDoc(cur);
    applyBatch(next, expectedRev, entry.inverseOps);

    set({
      doc: next,
      undoStack: stack.slice(0, -1),
      redoStack: trimHistoryToBudget([...get().redoStack, entry]),
      saveStatus: onCommit ? "saving" : "saved",
    });

    if (onCommit) {
      try {
        const res = await commitWithConflictRebase(
          entry.inverseOps,
          expectedRev,
          `Undo: ${entry.label}`,
          onCommit,
          refetchLatest
        );
        set((s) =>
          res.finalDoc
            ? { doc: res.finalDoc, saveStatus: "saved" }
            : s.doc && typeof res.revision === "number"
              ? { doc: { ...s.doc, revision: res.revision }, saveStatus: "saved" }
              : { saveStatus: "saved" }
        );
      } catch (err) {
        set({
          saveStatus: "error",
          lastError: err instanceof Error ? err.message : "Undo failed to persist",
        });
      }
    }
  },

  redo: async (onCommit, refetchLatest) => {
    const cur = get().doc;
    const stack = get().redoStack;
    if (!cur || stack.length === 0) return;
    const entry = stack[stack.length - 1];
    const expectedRev = cur.revision;
    const next = cloneDoc(cur);
    const applied = applyBatch(next, expectedRev, entry.ops);

    set({
      doc: next,
      redoStack: stack.slice(0, -1),
      undoStack: trimHistoryToBudget([
        ...get().undoStack,
        { ...entry, inverseOps: applied.inverse_ops },
      ]),
      saveStatus: onCommit ? "saving" : "saved",
    });

    if (onCommit) {
      try {
        const res = await commitWithConflictRebase(
          entry.ops,
          expectedRev,
          `Redo: ${entry.label}`,
          onCommit,
          refetchLatest
        );
        set((s) =>
          res.finalDoc
            ? { doc: res.finalDoc, saveStatus: "saved" }
            : s.doc && typeof res.revision === "number"
              ? { doc: { ...s.doc, revision: res.revision }, saveStatus: "saved" }
              : { saveStatus: "saved" }
        );
      } catch (err) {
        set({
          saveStatus: "error",
          lastError: err instanceof Error ? err.message : "Redo failed to persist",
        });
      }
    }
  },
}));
