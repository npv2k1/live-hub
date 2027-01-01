import { useEffect, useState } from "react";
import { events } from "../../bindings";
import { append, empty, type Transcript } from "./transcript";
import "./overlay.css";

const CAPTION_LIFETIME_MS = 7_000;

export function overlayText(state: Transcript): string {
	const text = state.pending.trim() || state.final.at(-1)?.text || "";
	return Array.from(text).slice(-240).join("");
}

export function CaptionOverlay() {
	const [text, setText] = useState("");
	useEffect(() => {
		document.documentElement.classList.add("caption-overlay");
		let state = empty();
		let active = false;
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
			clearTimeout(timer);
			state = empty();
			setText("");
		}
		void Promise.all([
			bind(
				events.sessionStatus.listen(({ payload }) => {
					active = payload.phase === "live";
					if (!active) clear();
				}),
			),
			bind(events.noteRef.listen(() => clear())),
			bind(
				events.caption.listen(({ payload }) => {
					if (!active || (payload.source && !payload.turnEnd)) return;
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
		]).catch(clear);
		return () => {
			disposed = true;
			clearTimeout(timer);
			for (const off of disposers) off();
		};
	}, []);
	return text ? (
		<div className="caption-overlay-text" role="status">
			{text}
		</div>
	) : null;
}
