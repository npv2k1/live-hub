import { describe, expect, it } from "vitest";
import { overlayText } from "./overlay";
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
