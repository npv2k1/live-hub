const platform =
	typeof navigator !== "undefined"
		? navigator.platform || navigator.userAgent
		: "";

export const IS_WINDOWS = /Win/i.test(platform);
export const IS_MAC = /Mac|iPhone|iPad|iPod/i.test(platform);
export const MOD_KEY = IS_MAC ? "⌘" : "Ctrl+";
export const KEYCHAIN_NAME = IS_MAC
	? "Keychain của macOS"
	: "Windows Credential Manager";
export const KEYCHAIN_SHORT = IS_MAC ? "Keychain" : "Credential Manager";
export const OS_NAME = IS_MAC ? "macOS" : "Windows";

export function isPrimaryMod(event: KeyboardEvent): boolean {
	return IS_MAC ? event.metaKey : event.ctrlKey;
}
