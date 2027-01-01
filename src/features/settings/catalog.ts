import type {
	AudioMode,
	DubVoice,
	Settings_Serialize,
	TranslationRegister,
} from "../../bindings";

export const DEFAULT_SETTINGS: Settings_Serialize = {
	theme: null,
	provider: "gemini",
	model: "gemini-4-live-translate",
	gatewayUrl: "",
	gatewayAuth: "bearer",
	audioMode: "dubOnly",
	dubVoice: "kore",
	customVoiceName: "",
	systemInstruction: "",
	glossary: "",
	translationRegister: "auto",
	inputTranscription: true,
	outputTranscription: true,
	playbackDelayMs: 1500,
	jitterBufferMs: 160,
	backgroundGain: 0.15,
	interruptPlayback: false,
	targetLanguage: "vi",
	sourceApp: null,
	outputDevice: null,
	gain: 0.85,
	echoTargetLanguage: false,
	autoReconnect: true,
	maxReconnectAttempts: 12,
	sessionResumption: true,
	contextWindowCompression: false,
	compressionTriggerTokens: null,
	compressionTargetTokens: null,
	activityHandling: "default",
	vadEnabled: true,
	startOfSpeechSensitivity: "default",
	endOfSpeechSensitivity: "default",
	prefixPaddingMs: null,
	silenceDurationMs: null,
};

export const GEMINI_LANGUAGES: ReadonlyArray<[string, string]> = [
	["vi", "Tiếng Việt (vi)"],
	["en", "English (en)"],
	["zh-CN", "中文 · 简体 (zh-CN)"],
	["zh-TW", "中文 · 繁體 (zh-TW)"],
	["ja", "日本語 (ja)"],
	["ko", "한국어 (ko)"],
	["fr", "Français (fr)"],
	["de", "Deutsch (de)"],
	["es", "Español (es)"],
	["es-419", "Español · Latinoamérica (es-419)"],
	["th", "ไทย (th)"],
	["id", "Bahasa Indonesia (id)"],
	["ms", "Bahasa Melayu (ms)"],
	["fil", "Filipino (fil)"],
	["hi", "हिन्दी (hi)"],
	["ru", "Русский (ru)"],
	["pt-BR", "Português · Brasil (pt-BR)"],
	["pt-PT", "Português · Portugal (pt-PT)"],
	["it", "Italiano (it)"],
	["ar", "العربية (ar)"],
	["nl", "Nederlands (nl)"],
	["pl", "Polski (pl)"],
	["tr", "Türkçe (tr)"],
	["uk", "Українська (uk)"],
	["sv", "Svenska (sv)"],
	["da", "Dansk (da)"],
	["fi", "Suomi (fi)"],
	["nb", "Norsk Bokmål (nb)"],
	["cs", "Čeština (cs)"],
	["sk", "Slovenčina (sk)"],
	["hu", "Magyar (hu)"],
	["ro", "Română (ro)"],
	["bg", "Български (bg)"],
	["el", "Ελληνικά (el)"],
	["hr", "Hrvatski (hr)"],
	["sr", "Српски (sr)"],
	["sl", "Slovenščina (sl)"],
	["et", "Eesti (et)"],
	["lv", "Latviešu (lv)"],
	["lt", "Lietuvių (lt)"],
	["ca", "Català (ca)"],
	["eu", "Euskara (eu)"],
	["gl", "Galego (gl)"],
	["he", "עברית (he)"],
	["fa", "فارسی (fa)"],
	["ur", "اردو (ur)"],
	["bn", "বাংলা (bn)"],
	["ta", "தமிழ் (ta)"],
	["te", "తెలుగు (te)"],
	["mr", "मराठी (mr)"],
	["gu", "ગુજરાતી (gu)"],
	["kn", "ಕನ್ನಡ (kn)"],
	["ml", "മലയാളം (ml)"],
	["pa", "ਪੰਜਾਬੀ (pa)"],
	["si", "සිංහල (si)"],
	["ne", "नेपाली (ne)"],
	["km", "ខ្មែរ (km)"],
	["lo", "ລາວ (lo)"],
	["my", "မြန်မာ (my)"],
	["zh", "中文 (zh)"],
	["mn", "Монгол (mn)"],
	["ka", "ქართული (ka)"],
	["hy", "Հայերեն (hy)"],
	["az", "Azərbaycan (az)"],
	["kk", "Қазақ (kk)"],
	["uz", "Oʻzbek (uz)"],
	["sw", "Kiswahili (sw)"],
	["af", "Afrikaans (af)"],
	["am", "አማርኛ (am)"],
	["zu", "isiZulu (zu)"],
	["is", "Íslenska (is)"],
	["ga", "Gaeilge (ga)"],
	["cy", "Cymraeg (cy)"],
	["sq", "Shqip (sq)"],
	["mk", "Македонски (mk)"],
];

export const GEMINI_VOICES: ReadonlyArray<{
	id: DubVoice;
	label: string;
	hint: string;
}> = [
	{
		id: "original",
		label: "Mô phỏng từng người nói (mặc định Gemini 4)",
		hint: "Instant Voice Replication — giữ âm sắc và nhịp điệu người nói gốc",
	},
	{ id: "kore", label: "Kore · Nữ chắc chắn", hint: "Rõ ràng, cân bằng" },
	{
		id: "charon",
		label: "Charon · Nam trầm ổn",
		hint: "Điềm tĩnh, thuyết minh",
	},
	{ id: "puck", label: "Puck · Sôi nổi", hint: "Tự nhiên, linh hoạt" },
	{ id: "fenrir", label: "Fenrir · Nam mạnh mẽ", hint: "Nhấn nhá rõ ràng" },
	{ id: "aoede", label: "Aoede · Nữ nhẹ nhàng", hint: "Ấm áp, dễ nghe" },
	{ id: "leda", label: "Leda · Trẻ trung", hint: "Tươi sáng, thân thiện" },
	{ id: "orus", label: "Orus · Vững vàng", hint: "Trang trọng, tin tức" },
	{ id: "zephyr", label: "Zephyr · Tươi sáng", hint: "Nhanh nhẹn, hiện đại" },
	{
		id: "custom",
		label: "Giọng tùy chỉnh (2.000+ voice preset)",
		hint: "Nhập tên voice từ Google AI Studio",
	},
];

export const TRANSLATION_REGISTERS: ReadonlyArray<{
	id: TranslationRegister;
	label: string;
}> = [
	{ id: "auto", label: "Tự động theo ngữ cảnh" },
	{ id: "formal", label: "Trang trọng (họp hành, hội nghị)" },
	{ id: "casual", label: "Tự nhiên, thân mật (đời thường)" },
	{ id: "technical", label: "Kỹ thuật / Công nghệ (giữ thuật ngữ)" },
	{ id: "broadcast", label: "Phát thanh / Thuyết minh rõ ràng" },
];

export function isGemini4Model(model: string): boolean {
	return model.split("/").at(-1) !== "gemini-3.5-live-translate-preview";
}

export function shortModelLabel(model: string): string {
	const name = model.split("/").at(-1) ?? model;
	if (name === "gemini-4-live-translate") return "Gemini 4";
	if (name === "gemini-3.5-live-translate-preview") return "Gemini 3.5";
	return name;
}

export function languageShortLabel(code: string): string {
	const match = GEMINI_LANGUAGES.find(([id]) => id === code);
	if (match) return match[1].replace(/\s*\([^)]+\)$/, "");
	return code.toUpperCase();
}

export function voiceShortLabel(voice: DubVoice, custom: string): string {
	if (voice === "original") return "Mô phỏng giọng gốc";
	if (voice === "custom") return custom.trim() || "Tùy chỉnh";
	return voice.charAt(0).toUpperCase() + voice.slice(1);
}

export function audioModeShortLabel(mode: AudioMode): string {
	switch (mode) {
		case "dubOnly":
			return "Chỉ tiếng dịch";
		case "background":
			return "Dịch + nền gốc";
		case "original":
			return "Gốc + dịch";
		case "captionsOnly":
			return "Chỉ phụ đề";
	}
}
