import type { Caption } from "../../bindings";

export type Segment = { id: number; text: string; offsetMs: number | null };
export type Transcript = {
	final: Segment[];
	pending: string;
	pendingMs: number | null;
	turn: string;
	nextId: number;
};
export const empty = (): Transcript => ({
	final: [],
	pending: "",
	pendingMs: null,
	turn: "",
	nextId: 1,
});

function commit(state: Transcript) {
	const text = state.pending.trim();
	if (text) {
		state.final.push({ id: state.nextId++, text, offsetMs: state.pendingMs });
	}
	state.pending = "";
	state.pendingMs = null;
}

function apply(
	state: Transcript,
	text: string,
	finish: boolean,
	offsetMs: number | null = null,
	immutable = false,
) {
	// A provider snapshot covers the whole turn, even after a timeline split.
	const delta = text.startsWith(state.turn)
		? text.slice(state.turn.length)
		: text;
	const elapsed =
		offsetMs !== null && state.pendingMs !== null
			? offsetMs - state.pendingMs
			: 0;
	const boundary = /[\s.!?。！？]$/u.test(state.pending) || /^\s/u.test(delta);
	const split =
		delta.trim() !== "" && (elapsed >= 8000 || (elapsed >= 5000 && boundary));
	if (immutable && (split || finish)) state.final = [...state.final];
	if (split) commit(state);
	if (!state.pending.trim() && delta.trim()) state.pendingMs = offsetMs;
	state.pending += delta;
	state.turn = finish ? "" : state.turn + delta;
	if (finish) commit(state);
}

export function append(
	state: Transcript,
	text: string,
	finish: boolean,
	offsetMs: number | null = null,
): Transcript {
	const next = { ...state };
	apply(next, text, finish, offsetMs, true);
	return next;
}

export function replay(captions: Caption[]) {
	const source = empty();
	const output = empty();
	for (const caption of captions) {
		if (caption.turnEnd) {
			apply(source, "", true);
			apply(output, "", true);
		} else {
			apply(
				caption.source ? source : output,
				caption.text,
				caption.finished,
				caption.offsetMs,
			);
		}
	}
	return { source, output };
}
