import { create } from "zustand";
import { applyBatch, cloneDoc } from "./ops.ts";
import type { Timeline, TimelineOp } from "./types.ts";

export const MAX_UNDO_HISTORY = 150;

export interface HistoryEntry {
  label: string;
  ops: TimelineOp[];
  inverseOps: TimelineOp[];
}

export type SaveStatus = "idle" | "saving" | "saved" | "error";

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
    onCommit?: (ops: TimelineOp[], expectedRevision: number, label: string) => Promise<{ revision: number } | void>
  ) => Promise<void>;
  undo: (
    onCommit?: (ops: TimelineOp[], expectedRevision: number, label: string) => Promise<{ revision: number } | void>
  ) => Promise<void>;
  redo: (
    onCommit?: (ops: TimelineOp[], expectedRevision: number, label: string) => Promise<{ revision: number } | void>
  ) => Promise<void>;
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

  dispatchBatch: async (ops, label = "Edit timeline", onCommit) => {
    const cur = get().doc;
    if (!cur || ops.length === 0) return;
    const expectedRev = cur.revision;
    const next = cloneDoc(cur);
    const applied = applyBatch(next, expectedRev, ops);

    const nextUndo = [
      ...get().undoStack.slice(-(MAX_UNDO_HISTORY - 1)),
      { label, ops, inverseOps: applied.inverse_ops },
    ];
    set({
      doc: next,
      undoStack: nextUndo,
      redoStack: [],
      saveStatus: onCommit ? "saving" : "saved",
      lastError: null,
    });

    if (onCommit) {
      try {
        const server = await onCommit(ops, expectedRev, label);
        if (server && typeof server.revision === "number") {
          set((s) => (s.doc ? { doc: { ...s.doc, revision: server.revision }, saveStatus: "saved" } : { saveStatus: "saved" }));
        } else {
          set({ saveStatus: "saved" });
        }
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

  undo: async (onCommit) => {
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
      redoStack: [...get().redoStack.slice(-(MAX_UNDO_HISTORY - 1)), entry],
      saveStatus: onCommit ? "saving" : "saved",
    });

    if (onCommit) {
      try {
        const server = await onCommit(entry.inverseOps, expectedRev, `Undo: ${entry.label}`);
        if (server && typeof server.revision === "number") {
          set((s) => (s.doc ? { doc: { ...s.doc, revision: server.revision }, saveStatus: "saved" } : { saveStatus: "saved" }));
        } else {
          set({ saveStatus: "saved" });
        }
      } catch (err) {
        set({
          saveStatus: "error",
          lastError: err instanceof Error ? err.message : "Undo failed to persist",
        });
      }
    }
  },

  redo: async (onCommit) => {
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
      undoStack: [
        ...get().undoStack.slice(-(MAX_UNDO_HISTORY - 1)),
        { ...entry, inverseOps: applied.inverse_ops },
      ],
      saveStatus: onCommit ? "saving" : "saved",
    });

    if (onCommit) {
      try {
        const server = await onCommit(entry.ops, expectedRev, `Redo: ${entry.label}`);
        if (server && typeof server.revision === "number") {
          set((s) => (s.doc ? { doc: { ...s.doc, revision: server.revision }, saveStatus: "saved" } : { saveStatus: "saved" }));
        } else {
          set({ saveStatus: "saved" });
        }
      } catch (err) {
        set({
          saveStatus: "error",
          lastError: err instanceof Error ? err.message : "Redo failed to persist",
        });
      }
    }
  },
}));
