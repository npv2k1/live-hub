import { create } from "zustand";
import type {
	AudioMetrics,
	Caption,
	NoteRef,
	RequestLogEntry,
	SessionStatus,
} from "../../bindings";
import { append, empty, type Transcript } from "../subtitles/transcript";

const MAX_LIVE_LOGS = 500;

type State = {
	note: NoteRef | null;
	startNote: (note: NoteRef) => void;
	status: SessionStatus;
	metrics: AudioMetrics;
	source: Transcript;
	output: Transcript;
	liveLogs: RequestLogEntry[];
	logPaused: boolean;
	errorBadgeCount: number;
	setStatus: (status: SessionStatus) => void;
	setMetrics: (metrics: AudioMetrics) => void;
	caption: (caption: Caption) => void;
	appendLog: (entry: RequestLogEntry) => void;
	setLogPaused: (paused: boolean) => void;
	clearErrorBadge: () => void;
	clearLiveLogs: () => void;
	reset: () => void;
};

export const useSession = create<State>()((set) => ({
	note: null,
	startNote: (note) =>
		set({
			note,
			source: empty(),
			output: empty(),
			metrics: { inputDb: -60, outputDb: -60, bufferedMs: 0, underruns: 0 },
		}),
	status: {
		phase: "idle",
		latencyMs: null,
		reconnectAttempt: null,
		detail: null,
	},
	metrics: { inputDb: -60, outputDb: -60, bufferedMs: 0, underruns: 0 },
	source: empty(),
	output: empty(),
	liveLogs: [],
	logPaused: false,
	errorBadgeCount: 0,
	setStatus: (status) => set({ status }),
	setMetrics: (metrics) => set({ metrics }),
	caption: (event) =>
		set((state) => {
			if (event.turnEnd)
				return {
					source: append(state.source, "", true),
					output: append(state.output, "", true),
				};
			return event.source
				? {
						source: append(
							state.source,
							event.text,
							event.finished,
							event.offsetMs,
						),
					}
				: {
						output: append(
							state.output,
							event.text,
							event.finished,
							event.offsetMs,
						),
					};
		}),
	appendLog: (entry) =>
		set((state) => {
			const nextErr =
				entry.level === "err"
					? state.errorBadgeCount + 1
					: state.errorBadgeCount;
			if (state.logPaused) {
				return { errorBadgeCount: nextErr };
			}
			const nextLogs =
				state.liveLogs.length >= MAX_LIVE_LOGS
					? [...state.liveLogs.slice(-(MAX_LIVE_LOGS - 1)), entry]
					: [...state.liveLogs, entry];
			return { liveLogs: nextLogs, errorBadgeCount: nextErr };
		}),
	setLogPaused: (logPaused) => set({ logPaused }),
	clearErrorBadge: () => set({ errorBadgeCount: 0 }),
	clearLiveLogs: () => set({ liveLogs: [], errorBadgeCount: 0 }),
	reset: () => set({ source: empty(), output: empty() }),
}));
