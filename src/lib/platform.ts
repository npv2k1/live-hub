const platform =
	typeof navigator !== "undefined"
		? navigator.platform || navigator.userAgent
		: "";

export const IS_WINDOWS = /Win/i.test(platform);
export const IS_MAC = /Mac|iPhone|iPad|iPod/i.test(platform);
export const SUPPORTS_CAPTIONS_OVERLAY = IS_MAC || IS_WINDOWS;
export const MOD_KEY = IS_MAC ? "⌘" : "Ctrl+";
export const LOCAL_STORE_NAME = "file credentials.json trong ~/.live-hub";
export const LOCAL_STORE_SHORT = "file cục bộ";
export const OS_NAME = IS_MAC ? "macOS" : "Windows";

export function isPrimaryMod(event: KeyboardEvent): boolean {
	return IS_MAC ? event.metaKey : event.ctrlKey;
}
