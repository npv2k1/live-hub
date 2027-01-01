import { afterEach, describe, expect, it, vi } from "vitest";

describe("floating captions availability", () => {
	afterEach(() => {
		vi.unstubAllGlobals();
		vi.resetModules();
	});

	it.each([
		["MacIntel", true],
		["Win32", true],
		["Linux x86_64", false],
	])("matches %s", async (platform, supported) => {
		vi.stubGlobal("navigator", { platform });
		const { SUPPORTS_CAPTIONS_OVERLAY } = await import("./platform");
		expect(SUPPORTS_CAPTIONS_OVERLAY).toBe(supported);
	});
});
