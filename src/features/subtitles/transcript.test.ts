import { describe, expect, it } from "vitest";
import { append, empty, replay } from "./transcript";

describe("whole session notes", () => {
	it("joins delta fragments and commits", () => {
		expect(
			append(append(empty(), "Xin", false), " chào", true).final[0]?.text,
		).toBe("Xin chào");
	});
	it("does not duplicate snapshots", () => {
		expect(
			append(append(empty(), "Xin", false), "Xin chào", true).final[0]?.text,
		).toBe("Xin chào");
	});
	it("preserves early, late and long text", () => {
		const captions = Array.from({ length: 1000 }, (_, i) => ({
			source: i % 2 === 0,
			text: String(i),
			finished: true,
			turnEnd: false,
		}));
		captions.push({
			source: false,
			text: "a".repeat(9000),
			finished: false,
			turnEnd: false,
		});
		const { source, output } = replay(captions);
		expect(source.final[0]?.text).toBe("0");
		expect(source.final.at(-1)?.text).toBe("998");
		expect(output.final[0]?.text).toBe("1");
		expect(output.final).toHaveLength(500);
		expect(output.pending).toHaveLength(9000);
	});
});
