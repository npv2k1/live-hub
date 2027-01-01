import { RefreshCw } from "lucide-react";
import { useState } from "react";
import type {
	ActivityHandling,
	AudioMode,
	Choice,
	DubVoice,
	Settings_Serialize,
	SpeechSensitivity,
	TranslationRegister,
} from "../../bindings";
import { Switch } from "../../components/ui/switch";
import { IS_MAC, SUPPORTS_CAPTIONS_OVERLAY } from "../../lib/platform";
import {
	GEMINI_LANGUAGES,
	GEMINI_VOICES,
	isGemini4Model,
	TRANSLATION_REGISTERS,
} from "./catalog";

export const languages = GEMINI_LANGUAGES;

function parseOptionalInt(raw: string): number | null {
	const trimmed = raw.trim();
	if (!trimmed) return null;
	const n = Number(trimmed);
	return Number.isFinite(n) ? Math.round(n) : null;
}

export function GeminiSettingsSection({
	value,
	change,
	disabled,
}: {
	value: Settings_Serialize;
	change: (next: Settings_Serialize) => void;
	disabled: boolean;
}) {
	const isG4 = isGemini4Model(value.model);
	const knownLang = GEMINI_LANGUAGES.some(
		([code]) => code === value.targetLanguage,
	);
	const [customLangMode, setCustomLangMode] = useState(!knownLang);
	const selectedVoice = GEMINI_VOICES.find((v) => v.id === value.dubVoice);

	return (
		<>
			{!isG4 && (
				<div className="settings-warn-banner">
					Model 3.5 Preview không hỗ trợ giọng cố định và chỉ dẫn hệ thống.
					Chuyển sang <strong>Gemini 4 Live Translate</strong> để bật đầy đủ tùy
					chọn.
				</div>
			)}

			<div className="apple-grp">
				<div className="apple-r">
					<span className="apple-r-label">
						Ngôn ngữ đích
						<span className="apple-r-sub">70+ ngôn ngữ BCP-47</span>
					</span>
					{!customLangMode ? (
						<select
							className="apple-pop"
							aria-label="Ngôn ngữ đích"
							disabled={disabled}
							value={knownLang ? value.targetLanguage : "__custom__"}
							onChange={(e) => {
								if (e.target.value === "__custom__") {
									setCustomLangMode(true);
									return;
								}
								change({ ...value, targetLanguage: e.target.value });
							}}
						>
							{GEMINI_LANGUAGES.map(([code, name]) => (
								<option value={code} key={code}>
									{name}
								</option>
							))}
							<option value="__custom__">Mã BCP-47 khác…</option>
						</select>
					) : (
						<span style={{ display: "flex", gap: 6, alignItems: "center" }}>
							<input
								className="apple-input"
								type="text"
								aria-label="Mã ngôn ngữ BCP-47"
								disabled={disabled}
								placeholder="vd. zh-CN, pt-BR"
								value={value.targetLanguage}
								onChange={(e) =>
									change({ ...value, targetLanguage: e.target.value.trim() })
								}
							/>
							<button
								type="button"
								className="apple-pop"
								disabled={disabled}
								onClick={() => setCustomLangMode(false)}
							>
								Danh sách
							</button>
						</span>
					)}
				</div>

				<div className="apple-r">
					<span className="apple-r-label">
						Giọng dịch
						<span
							className={`apple-r-sub ${value.dubVoice === "original" ? "warn" : ""}`}
						>
							{value.dubVoice === "original"
								? "Chế độ mô phỏng có thể tự đổi giọng qua lại dù cùng một người nói. Chọn giọng cố định (Kore, Charon, Puck…) để ổn định."
								: (selectedVoice?.hint ?? "Giọng cố định xuyên suốt phiên")}
						</span>
					</span>
					<select
						className="apple-pop"
						aria-label="Giọng dịch"
						disabled={disabled || !isG4}
						value={value.dubVoice}
						onChange={(e) =>
							change({ ...value, dubVoice: e.target.value as DubVoice })
						}
					>
						{GEMINI_VOICES.map((v) => (
							<option value={v.id} key={v.id}>
								{v.label}
							</option>
						))}
					</select>
				</div>

				{isG4 && value.dubVoice === "custom" && (
					<div className="apple-r">
						<span className="apple-r-label">
							Tên giọng preset
							<span className="apple-r-sub">
								Tối đa 64 ký tự từ Google AI Studio
							</span>
						</span>
						<input
							className="apple-input"
							type="text"
							disabled={disabled}
							placeholder="vd. Kore, Puck, Zephyr…"
							value={value.customVoiceName}
							onChange={(e) =>
								change({ ...value, customVoiceName: e.target.value })
							}
						/>
					</div>
				)}

				<div className="apple-r">
					<span className="apple-r-label">Phong cách dịch</span>
					<select
						className="apple-pop"
						aria-label="Phong cách dịch"
						disabled={disabled || !isG4}
						value={value.translationRegister}
						onChange={(e) =>
							change({
								...value,
								translationRegister: e.target.value as TranslationRegister,
							})
						}
					>
						{TRANSLATION_REGISTERS.map((r) => (
							<option value={r.id} key={r.id}>
								{r.label}
							</option>
						))}
					</select>
				</div>
			</div>

			<div className="apple-sh">Chỉ dẫn và thuật ngữ</div>
			<div className="apple-grp">
				<div
					style={{
						padding: "10px 13px",
						borderBottom: "0.5px solid var(--line)",
					}}
				>
					<div style={{ display: "flex", justifyContent: "space-between" }}>
						<label htmlFor="si-input">
							Chỉ dẫn hệ thống{" "}
							<span className="apple-code">systemInstruction</span>
						</label>
						<span className="apple-r-value" style={{ fontSize: 11 }}>
							{value.systemInstruction.length}/4000
						</span>
					</div>
					<textarea
						id="si-input"
						className="apple-ta"
						rows={2}
						maxLength={4000}
						disabled={disabled || !isG4}
						placeholder="Ví dụ: Xưng hô lịch sự, dịch tự nhiên ngắn gọn để kịp nghe trực tiếp. Giữ nguyên tên riêng."
						value={value.systemInstruction}
						onChange={(e) =>
							change({ ...value, systemInstruction: e.target.value })
						}
					/>
				</div>
				<div style={{ padding: "10px 13px" }}>
					<div style={{ display: "flex", justifyContent: "space-between" }}>
						<label htmlFor="gl-input">
							Bảng thuật ngữ <span className="apple-code">glossary</span>
						</label>
						<span className="apple-r-value" style={{ fontSize: 11 }}>
							{value.glossary.length}/4000
						</span>
					</div>
					<textarea
						id="gl-input"
						className="apple-ta"
						rows={2}
						maxLength={4000}
						disabled={disabled || !isG4}
						placeholder="deployment pipeline => quy trình triển khai"
						value={value.glossary}
						onChange={(e) => change({ ...value, glossary: e.target.value })}
					/>
				</div>
			</div>

			<div className="apple-sh">Chép lời và ngôn ngữ</div>
			<div className="apple-grp">
				<div className="apple-r">
					<span className="apple-r-label">
						Phát lại lời nói cùng ngôn ngữ đích
						<span className="apple-r-sub apple-code">echoTargetLanguage</span>
					</span>
					<Switch
						checked={value.echoTargetLanguage}
						disabled={disabled}
						ariaLabel="Phát lại lời nói cùng ngôn ngữ đích"
						onChange={(next) => change({ ...value, echoTargetLanguage: next })}
					/>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">
						Chép lời gốc
						<span className="apple-r-sub apple-code">inputTranscription</span>
					</span>
					<Switch
						checked={value.inputTranscription}
						disabled={disabled}
						ariaLabel="Chép lời gốc"
						onChange={(next) => change({ ...value, inputTranscription: next })}
					/>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">
						Chép bản dịch
						<span className="apple-r-sub apple-code">outputTranscription</span>
					</span>
					<Switch
						checked={
							value.audioMode === "captionsOnly" || value.outputTranscription
						}
						disabled={disabled || value.audioMode === "captionsOnly"}
						ariaLabel="Chép bản dịch"
						onChange={(next) => change({ ...value, outputTranscription: next })}
					/>
				</div>
			</div>
		</>
	);
}

export function AudioSettingsSection({
	value,
	change,
	apps,
	devices,
	disabled,
	refresh,
}: {
	value: Settings_Serialize;
	change: (next: Settings_Serialize) => void;
	apps: Choice[];
	devices: Choice[];
	disabled: boolean;
	refresh: () => void;
}) {
	return (
		<>
			<div className="apple-grp">
				<div className="apple-r">
					<span className="apple-r-label">Nguồn âm thanh</span>
					<select
						className="apple-pop"
						aria-label="Nguồn âm thanh"
						disabled={disabled}
						value={value.sourceApp ?? ""}
						onChange={(e) =>
							change({ ...value, sourceApp: e.target.value || null })
						}
					>
						<option value="">Toàn hệ thống</option>
						{value.sourceApp !== null &&
							!apps.some((a) => a.id === value.sourceApp) && (
								<option value={value.sourceApp}>Ứng dụng cũ (chọn lại)</option>
							)}
						{apps.map((a) => (
							<option value={a.id} key={a.id}>
								{a.label}
							</option>
						))}
					</select>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">Thiết bị đầu ra</span>
					<span style={{ display: "flex", gap: 6, alignItems: "center" }}>
						<select
							className="apple-pop"
							aria-label="Thiết bị đầu ra"
							disabled={disabled || value.audioMode === "captionsOnly"}
							value={value.outputDevice ?? ""}
							onChange={(e) =>
								change({ ...value, outputDevice: e.target.value || null })
							}
						>
							<option value="">Mặc định của hệ thống</option>
							{value.outputDevice &&
								!devices.some((a) => a.id === value.outputDevice) && (
									<option value={value.outputDevice}>
										Thiết bị cũ (chọn lại)
									</option>
								)}
							{devices.map((a) => (
								<option key={a.id} value={a.id}>
									{a.label}
								</option>
							))}
						</select>
						<button
							type="button"
							className="apple-pop"
							aria-label="Làm mới ứng dụng và thiết bị"
							title="Làm mới"
							disabled={disabled}
							onClick={refresh}
						>
							<RefreshCw size={13} />
						</button>
					</span>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">
						Chế độ âm thanh
						{!IS_MAC &&
							value.audioMode !== "original" &&
							value.audioMode !== "captionsOnly" && (
								<span className="apple-r-sub warn">
									Windows hỗ trợ Gốc + dịch hoặc Chỉ phụ đề qua WASAPI loopback.
								</span>
							)}
					</span>
					<select
						className="apple-pop"
						aria-label="Chế độ âm thanh"
						disabled={disabled}
						value={value.audioMode}
						onChange={(e) =>
							change({ ...value, audioMode: e.target.value as AudioMode })
						}
					>
						<option value="dubOnly">Chỉ tiếng dịch</option>
						<option value="background">Tiếng dịch + nền gốc</option>
						<option value="original">Gốc + dịch</option>
						{SUPPORTS_CAPTIONS_OVERLAY && (
							<option value="captionsOnly">
								Chỉ phụ đề nổi (giữ tiếng gốc)
							</option>
						)}
					</select>
				</div>
				<div className="apple-r">
					<label htmlFor="dub-gain">Âm lượng bản dịch</label>
					<span
						style={{
							display: "flex",
							alignItems: "center",
							gap: 10,
							width: 240,
						}}
					>
						<input
							id="dub-gain"
							type="range"
							min="0"
							max="1"
							step="0.05"
							disabled={disabled || value.audioMode === "captionsOnly"}
							value={value.gain ?? 0.85}
							style={{ flex: 1, accentColor: "var(--kb)" }}
							onChange={(e) =>
								change({ ...value, gain: Number(e.target.value) })
							}
						/>
						<span className="apple-r-value" style={{ width: 38 }}>
							{Math.round((value.gain ?? 0.85) * 100)}%
						</span>
					</span>
				</div>
				{value.audioMode === "background" && (
					<div className="apple-r">
						<label htmlFor="bg-gain">Âm lượng nền gốc</label>
						<span
							style={{
								display: "flex",
								alignItems: "center",
								gap: 10,
								width: 240,
							}}
						>
							<input
								id="bg-gain"
								type="range"
								min="0.05"
								max="0.5"
								step="0.05"
								disabled={disabled}
								value={value.backgroundGain ?? 0.15}
								style={{ flex: 1, accentColor: "var(--kb)" }}
								onChange={(e) =>
									change({ ...value, backgroundGain: Number(e.target.value) })
								}
							/>
							<span className="apple-r-value" style={{ width: 38 }}>
								{Math.round((value.backgroundGain ?? 0.15) * 100)}%
							</span>
						</span>
					</div>
				)}
			</div>

			<div className="apple-sh">Chống đứt quãng</div>
			<div className="apple-grp">
				<div className="apple-r">
					<span className="apple-r-label">
						Bộ đệm ban đầu
						<span className="apple-r-sub">
							Chỉ áp dụng một lần lúc bắt đầu để tích sẵn tiếng mượt.
						</span>
					</span>
					<select
						className="apple-pop"
						aria-label="Bộ đệm ban đầu"
						disabled={disabled}
						value={value.playbackDelayMs}
						onChange={(e) =>
							change({ ...value, playbackDelayMs: Number(e.target.value) })
						}
					>
						<option value={0}>Tắt · Phát ngay</option>
						<option value={300}>300 ms</option>
						<option value={600}>600 ms</option>
						<option value={1000}>1 giây</option>
						<option value={1500}>1,5 giây</option>
						<option value={2000}>2 giây (khuyên dùng)</option>
						<option value={3000}>3 giây (mạng yếu)</option>
					</select>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">
						Bộ đệm chống giật <span className="apple-code">jitter buffer</span>
						<span className="apple-r-sub">
							Tự gom nhẹ sau khoảng lặng hoặc hụt gói để tránh tiếng bị vấp.
						</span>
					</span>
					<select
						className="apple-pop"
						aria-label="Bộ đệm chống giật"
						disabled={disabled}
						value={value.jitterBufferMs}
						onChange={(e) =>
							change({ ...value, jitterBufferMs: Number(e.target.value) })
						}
					>
						<option value={0}>Tắt (0 ms)</option>
						<option value={80}>80 ms</option>
						<option value={120}>120 ms</option>
						<option value={160}>160 ms (khuyên dùng)</option>
						<option value={250}>250 ms</option>
						<option value={400}>400 ms</option>
					</select>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">
						Cắt tiếng dịch khi nguồn nói chen
						<span className="apple-r-sub">
							Khuyên TẮT để câu dịch không bị ngắt cụt giữa chừng.
						</span>
					</span>
					<Switch
						checked={value.interruptPlayback}
						disabled={disabled}
						ariaLabel="Cắt tiếng dịch khi nguồn nói chen"
						onChange={(next) => change({ ...value, interruptPlayback: next })}
					/>
				</div>
			</div>
		</>
	);
}

export function ConnectionSettingsSection({
	value,
	change,
	disabled,
}: {
	value: Settings_Serialize;
	change: (next: Settings_Serialize) => void;
	disabled: boolean;
}) {
	return (
		<>
			<div className="apple-grp">
				<div className="apple-r">
					<span className="apple-r-label">
						Tự động kết nối lại
						<span className="apple-r-sub">
							Tự nối lại theo backoff khi mất mạng hoặc hết hạn phiên.
						</span>
					</span>
					<Switch
						checked={value.autoReconnect}
						disabled={disabled}
						ariaLabel="Tự động kết nối lại"
						onChange={(next) => change({ ...value, autoReconnect: next })}
					/>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">Số lần thử tối đa</span>
					<select
						className="apple-pop"
						aria-label="Số lần thử tối đa"
						disabled={disabled || !value.autoReconnect}
						value={value.maxReconnectAttempts}
						onChange={(e) =>
							change({
								...value,
								maxReconnectAttempts: Number(e.target.value),
							})
						}
					>
						<option value={6}>6 lần</option>
						<option value={12}>12 lần (mặc định)</option>
						<option value={30}>30 lần</option>
						<option value={0}>Không giới hạn</option>
					</select>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">
						Khôi phục phiên
						<span className="apple-r-sub apple-code">sessionResumption</span>
					</span>
					<Switch
						checked={value.sessionResumption}
						disabled={disabled}
						ariaLabel="Khôi phục phiên"
						onChange={(next) => change({ ...value, sessionResumption: next })}
					/>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">
						Xử lý hoạt động
						<span className="apple-r-sub apple-code">activityHandling</span>
					</span>
					<select
						className="apple-pop"
						aria-label="Xử lý hoạt động"
						disabled={disabled}
						value={value.activityHandling}
						onChange={(e) =>
							change({
								...value,
								activityHandling: e.target.value as ActivityHandling,
							})
						}
					>
						<option value="default">Mặc định của model</option>
						<option value="noInterruption">Không ngắt lời</option>
						<option value="startOfActivityInterrupts">
							Ngắt khi có lời mới
						</option>
					</select>
				</div>
			</div>

			<div className="apple-sh">Nén ngữ cảnh trượt</div>
			<div className="apple-grp">
				<div className="apple-r">
					<span className="apple-r-label">
						Bật nén ngữ cảnh
						<span className="apple-r-sub apple-code">
							contextWindowCompression
						</span>
					</span>
					<Switch
						checked={value.contextWindowCompression}
						disabled={disabled}
						ariaLabel="Bật nén ngữ cảnh"
						onChange={(next) =>
							change({ ...value, contextWindowCompression: next })
						}
					/>
				</div>
				{value.contextWindowCompression && (
					<>
						<div className="apple-r">
							<label htmlFor="trigger-tokens">Trigger tokens (tùy chọn)</label>
							<input
								id="trigger-tokens"
								className="apple-input num"
								type="number"
								min={1024}
								step={512}
								disabled={disabled}
								placeholder="80% window"
								value={value.compressionTriggerTokens ?? ""}
								onChange={(e) =>
									change({
										...value,
										compressionTriggerTokens: parseOptionalInt(e.target.value),
									})
								}
							/>
						</div>
						<div className="apple-r">
							<label htmlFor="target-tokens">Target tokens (tùy chọn)</label>
							<input
								id="target-tokens"
								className="apple-input num"
								type="number"
								min={1024}
								step={512}
								disabled={disabled}
								placeholder="50% trigger"
								value={value.compressionTargetTokens ?? ""}
								onChange={(e) =>
									change({
										...value,
										compressionTargetTokens: parseOptionalInt(e.target.value),
									})
								}
							/>
						</div>
					</>
				)}
			</div>

			<div className="apple-sh">Nhận diện giọng nói (VAD)</div>
			<div className="apple-grp">
				<div className="apple-r">
					<span className="apple-r-label">
						Tự động nhận diện giọng nói phía máy chủ
						<span className="apple-r-sub apple-code">
							automaticActivityDetection
						</span>
					</span>
					<Switch
						checked={value.vadEnabled}
						disabled={disabled}
						ariaLabel="Tự động nhận diện giọng nói"
						onChange={(next) => change({ ...value, vadEnabled: next })}
					/>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">Độ nhạy bắt đầu nói</span>
					<select
						className="apple-pop"
						aria-label="Độ nhạy bắt đầu nói"
						disabled={disabled || !value.vadEnabled}
						value={value.startOfSpeechSensitivity}
						onChange={(e) =>
							change({
								...value,
								startOfSpeechSensitivity: e.target.value as SpeechSensitivity,
							})
						}
					>
						<option value="default">Mặc định</option>
						<option value="high">Cao (bắt nhanh)</option>
						<option value="low">Thấp (giảm nhiễu)</option>
					</select>
				</div>
				<div className="apple-r">
					<span className="apple-r-label">Độ nhạy kết thúc nói</span>
					<select
						className="apple-pop"
						aria-label="Độ nhạy kết thúc nói"
						disabled={disabled || !value.vadEnabled}
						value={value.endOfSpeechSensitivity}
						onChange={(e) =>
							change({
								...value,
								endOfSpeechSensitivity: e.target.value as SpeechSensitivity,
							})
						}
					>
						<option value="default">Mặc định</option>
						<option value="high">Cao (ngắt nhanh)</option>
						<option value="low">Thấp (chờ lâu hơn)</option>
					</select>
				</div>
				<div className="apple-r">
					<label htmlFor="prefix-pad">Prefix padding (ms)</label>
					<input
						id="prefix-pad"
						className="apple-input num"
						type="number"
						min={0}
						max={2000}
						step={20}
						disabled={disabled || !value.vadEnabled}
						placeholder="100"
						value={value.prefixPaddingMs ?? ""}
						onChange={(e) =>
							change({
								...value,
								prefixPaddingMs: parseOptionalInt(e.target.value),
							})
						}
					/>
				</div>
				<div className="apple-r">
					<label htmlFor="silence-ms">Silence duration (ms)</label>
					<input
						id="silence-ms"
						className="apple-input num"
						type="number"
						min={100}
						max={10000}
						step={50}
						disabled={disabled || !value.vadEnabled}
						placeholder="500"
						value={value.silenceDurationMs ?? ""}
						onChange={(e) =>
							change({
								...value,
								silenceDurationMs: parseOptionalInt(e.target.value),
							})
						}
					/>
				</div>
			</div>
		</>
	);
}
