import { useEffect, useState } from "react";
import { commands, events, type Phase } from "../../bindings";
import { append, empty, type Transcript } from "./transcript";
import "./overlay.css";

const CAPTION_LIFETIME_MS = 7_000;

export function overlayText(state: Transcript): string {
	const text = state.pending.trim() || state.final.at(-1)?.text || "";
	return Array.from(text).slice(-240).join("");
}

export function subscribeOverlay(setText: (text: string) => void) {
	let state = empty();
	let active = false;
	let statusRevision = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;
	let disposed = false;
	const disposers: (() => void)[] = [];
	function bind(handle: Promise<() => void>) {
		return handle.then((off) => {
			if (disposed) off();
			else disposers.push(off);
		});
	}
	function clear() {
		if (disposed) return;
		clearTimeout(timer);
		state = empty();
		setText("");
	}
	function applyPhase(phase: Phase) {
		active = phase === "live";
		if (!active) clear();
	}
	void Promise.all([
		bind(
			events.sessionStatus.listen(({ payload }) => {
				if (disposed) return;
				statusRevision++;
				applyPhase(payload.phase);
			}),
		),
		bind(events.noteRef.listen(() => clear())),
		bind(
			events.caption.listen(({ payload }) => {
				if (disposed || !active || (payload.source && !payload.turnEnd)) return;
				state = append(
					state,
					payload.turnEnd ? "" : payload.text,
					payload.finished || payload.turnEnd,
					payload.offsetMs,
				);
				state.final = state.final.slice(-1);
				setText(overlayText(state));
				clearTimeout(timer);
				timer = setTimeout(clear, CAPTION_LIFETIME_MS);
			}),
		),
	])
		.then(async () => {
			if (disposed) return;
			// A late-mounted/reloaded overlay may have missed earlier Live events.
			const revision = statusRevision;
			const status = await commands.getStatus();
			// An event received during the request is newer than the snapshot.
			if (!disposed && revision === statusRevision) applyPhase(status.phase);
		})
		.catch(() => {
			if (!disposed && statusRevision === 0) clear();
		});
	return () => {
		if (disposed) return;
		disposed = true;
		clearTimeout(timer);
		for (const off of disposers) off();
	};
}

export function CaptionOverlay() {
	const [text, setText] = useState("");
	useEffect(() => {
		document.documentElement.classList.add("caption-overlay");
		return subscribeOverlay(setText);
	}, []);
	return text ? (
		<div className="caption-overlay-text" role="status">
			{text}
		</div>
	) : null;
}
