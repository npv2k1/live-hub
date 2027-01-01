import { afterEach, describe, expect, it, vi } from "vitest";
import {
	type Caption_Serialize,
	commands,
	events,
	type Phase,
	type SessionStatus_Serialize,
} from "../../bindings";
import { overlayText, subscribeOverlay } from "./overlay";
import { append, empty } from "./transcript";

describe("caption overlay", () => {
	it("renders pending and final translated text without retaining old turns", () => {
		let state = append(empty(), "Xin", false);
		expect(overlayText(state)).toBe("Xin");
		state = append(state, "Xin chào", true);
		expect(overlayText(state)).toBe("Xin chào");
		state = append(state, "Tạm biệt", false);
		expect(overlayText(state)).toBe("Tạm biệt");
		expect(overlayText(empty())).toBe("");
	});
	it("bounds rendered text without splitting Unicode surrogate pairs", () => {
		const text = "😀".repeat(300);
		const state = append(empty(), text, true);
		expect(overlayText(state)).toBe("😀".repeat(240));
	});
});

function mockOverlay() {
	const listeners = new Map<string, (payload: unknown) => void>();
	vi.spyOn(events.sessionStatus, "listen").mockImplementation(async (cb) => {
		listeners.set("status", (payload) =>
			cb({
				event: "session-status",
				id: 1,
				payload: payload as SessionStatus_Serialize,
			}),
		);
		return () => {
			listeners.delete("status");
		};
	});
	vi.spyOn(events.caption, "listen").mockImplementation(async (cb) => {
		listeners.set("caption", (payload) =>
			cb({ event: "caption", id: 2, payload: payload as Caption_Serialize }),
		);
		return () => {
			listeners.delete("caption");
		};
	});
	vi.spyOn(events.noteRef, "listen").mockResolvedValue(() => {});
	const snapshot = vi.spyOn(commands, "getStatus");
	const render = vi.fn<(text: string) => void>();
	return {
		snapshot,
		render,
		start: () => subscribeOverlay(render),
		phase: (phase: Phase) => listeners.get("status")?.(status(phase)),
		caption: (text: string) =>
			listeners.get("caption")?.({
				source: false,
				text,
				finished: true,
				turnEnd: false,
				offsetMs: 1000,
			}),
	};
}

function status(phase: Phase): SessionStatus_Serialize {
	return { phase, latencyMs: null, reconnectAttempt: null, detail: null };
}

describe("overlay subscription lifecycle", () => {
	afterEach(() => vi.restoreAllMocks());

	it("renders subsequent captions after mounting or reloading during Live", async () => {
		const mock = mockOverlay();
		mock.snapshot.mockResolvedValue(status("live"));
		const stop = mock.start();
		try {
			await vi.waitFor(() => expect(mock.snapshot).toHaveBeenCalledTimes(1));
			mock.caption("Sau khi tải");
			expect(mock.render).toHaveBeenLastCalledWith("Sau khi tải");
			stop();
			const stopReload = mock.start();
			try {
				await vi.waitFor(() => expect(mock.snapshot).toHaveBeenCalledTimes(2));
				mock.caption("Sau khi tải lại");
				expect(mock.render).toHaveBeenLastCalledWith("Sau khi tải lại");
				mock.phase("stopping");
				mock.caption("Phụ đề muộn");
				expect(mock.render).toHaveBeenLastCalledWith("");
			} finally {
				stopReload();
			}
		} finally {
			stop();
		}
	});

	it("does not restore Live from a stale snapshot after Stop", async () => {
		const mock = mockOverlay();
		let resolveSnapshot!: (value: SessionStatus_Serialize) => void;
		const pending = new Promise<SessionStatus_Serialize>((resolve) => {
			resolveSnapshot = resolve;
		});
		mock.snapshot.mockReturnValue(pending);
		const stop = mock.start();
		try {
			await vi.waitFor(() => expect(mock.snapshot).toHaveBeenCalledOnce());
			mock.phase("live");
			mock.caption("Đang dịch");
			expect(mock.render).toHaveBeenLastCalledWith("Đang dịch");
			mock.phase("stopping");
			resolveSnapshot(status("live"));
			await pending;
			mock.caption("Phụ đề muộn");
			expect(mock.render).toHaveBeenLastCalledWith("");
		} finally {
			stop();
		}
	});
});
