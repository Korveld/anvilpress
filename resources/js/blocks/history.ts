import type { Caret } from '@/blocks/caret';
import { reduce } from '@/blocks/document';
import type { Action, EditorBlock } from '@/blocks/document';

/** A state to go back (or forward) to, with where the caret was in it. */
interface Step {
    blocks: EditorBlock[];
    caret: Caret | null;
}

export interface History {
    blocks: EditorBlock[];
    past: Step[];
    future: Step[];
    /** The last edit, which typing in the same block soon after joins rather than starting a step of its own. */
    last: { blockId: string | null; at: number } | null;
}

export type HistoryAction =
    | {
          type: 'edit';
          action: Action;
          caret: Caret | null;
          at: number;
          /** Part of the same user action as the edit before it, such as removing a block merged into another. */
          joined: boolean;
      }
    | { type: 'undo'; caret: Caret | null }
    | { type: 'redo'; caret: Caret | null };

const LIMIT = 200;
/** Typing in one block with pauses shorter than this is one step to undo. */
const TYPING_PAUSE = 1000;

export function startHistory(blocks: EditorBlock[]): History {
    return { blocks, past: [], future: [], last: null };
}

export function reduceHistory(history: History, event: HistoryAction): History {
    switch (event.type) {
        case 'edit': {
            const blocks = reduce(history.blocks, event.action);
            if (blocks === history.blocks) return history;

            const typedId = event.action.type === 'update' ? event.action.id : null;
            const typingOn =
                typedId !== null &&
                history.last?.blockId === typedId &&
                event.at - history.last.at < TYPING_PAUSE &&
                history.past.length > 0;
            const last = { blockId: typedId, at: event.at };

            if (event.joined || typingOn) return { ...history, blocks, future: [], last };

            return {
                blocks,
                past: [...history.past, { blocks: history.blocks, caret: event.caret }].slice(-LIMIT),
                future: [],
                last,
            };
        }
        case 'undo': {
            const previous = history.past[history.past.length - 1];
            if (!previous) return history;

            return {
                blocks: previous.blocks,
                past: history.past.slice(0, -1),
                future: [{ blocks: history.blocks, caret: event.caret }, ...history.future],
                last: null,
            };
        }
        case 'redo': {
            const [next, ...rest] = history.future;
            if (!next) return history;

            return {
                blocks: next.blocks,
                past: [...history.past, { blocks: history.blocks, caret: event.caret }],
                future: rest,
                last: null,
            };
        }
    }
}

/** Which way a key press goes through the history: Cmd/Ctrl+Z back, Shift+Cmd/Ctrl+Z or Ctrl+Y forward. */
export function historyKey(event: {
    key: string;
    metaKey: boolean;
    ctrlKey: boolean;
    shiftKey: boolean;
    altKey: boolean;
}) {
    const primary = event.metaKey || event.ctrlKey;
    if (!primary || event.altKey) return null;

    const key = event.key.toLowerCase();
    if (key === 'z') return event.shiftKey ? 'redo' : 'undo';
    if (key === 'y' && event.ctrlKey && !event.shiftKey) return 'redo';

    return null;
}
