import {
	AudioLines,
	ChevronLeft,
	KeyRound,
	Moon,
	Palette,
	Search,
	Server,
	Sparkles,
	Sun,
	Volume2,
	Wifi,
} from "lucide-react";
import { useMemo, useState } from "react";
import type {
	Choice,
	CredentialSource,
	GatewayAuth,
	ProviderChoice,
	Settings_Serialize,
} from "../../bindings";
import { IS_MAC, LOCAL_STORE_NAME, OS_NAME } from "../../lib/platform";
import { keyLabel } from "../credentials/dialog";
import { DEFAULT_SETTINGS, isGemini4Model } from "./catalog";
import {
	AudioSettingsSection,
	ConnectionSettingsSection,
	GeminiSettingsSection,
} from "./settings";

export type ThemePreference = "system" | "light" | "dark";

type CategoryId = "provider" | "gemini" | "audio" | "connection" | "system";

const CATEGORIES: ReadonlyArray<{
	id: CategoryId;
	label: string;
	color: string;
	keywords: string;
}> = [
	{
		id: "provider",
		label: "Provider và model",
		color: "#0a7cf0",
		keywords: "provider model gemini gateway api key file cục bộ",
	},
	{
		id: "gemini",
		label: "Gemini Live Translate",
		color: "#8e44d6",
		keywords:
			"ngôn ngữ giọng voice phong cách glossary system instruction chép lời",
	},
	{
		id: "audio",
		label: "Âm thanh",
		color: "#e5334b",
		keywords: "nguồn thiết bị loa âm lượng đệm jitter buffer cắt tiếng",
	},
	{
		id: "connection",
		label: "Kết nối và nâng cao",
		color: "#28cd41",
		keywords: "reconnect resumption vad compression token activity",
	},
	{
		id: "system",
		label: "Giao diện và quyền",
		color: "#ff9500",
		keywords: "sáng tối theme quyền ghi âm macos",
	},
];

function CategoryIcon({ id }: { id: CategoryId }) {
	switch (id) {
		case "provider":
			return <Server size={13} />;
		case "gemini":
			return <Sparkles size={13} />;
		case "audio":
			return <Volume2 size={13} />;
		case "connection":
			return <Wifi size={13} />;
		case "system":
			return <Palette size={13} />;
	}
}

export function SettingsWorkspace({
	value,
	change,
	providers,
	apps,
	devices,
	credential,
	authorized,
	disabled,
	theme,
	resolvedTheme,
	onTheme,
	onToggleTheme,
	onBack,
	onKey,
	onPermission,
	refresh,
	onSave,
	onDiscard,
	dirty,
}: {
	value: Settings_Serialize;
	change: (next: Settings_Serialize | null) => void;
	providers: ProviderChoice[];
	apps: Choice[];
	devices: Choice[];
	credential: CredentialSource | null;
	authorized: boolean | undefined;
	disabled: boolean;
	theme: ThemePreference;
	resolvedTheme: "light" | "dark";
	onTheme: (next: ThemePreference) => void;
	onToggleTheme: () => void;
	onBack: () => void;
	onKey: () => void;
	onPermission: () => void;
	refresh: () => void;
	onSave: () => void;
	onDiscard: () => void;
	dirty: boolean;
}) {
	const [category, setCategory] = useState<CategoryId>("gemini");
	const [search, setSearch] = useState("");
	const models = providers.find((p) => p.id === value.provider)?.models ?? [];
	const isG4 = isGemini4Model(value.model);

	const visibleCats = useMemo(() => {
		const q = search.trim().toLowerCase();
		if (!q) return CATEGORIES;
		return CATEGORIES.filter(
			(c) => c.label.toLowerCase().includes(q) || c.keywords.includes(q),
		);
	}, [search]);

	const activeCat = CATEGORIES.find((c) => c.id === category) ?? CATEGORIES[0];

	return (
		<div className="app-frame">
			<aside
				className="apple-sidebar settings-side"
				aria-label="Danh mục cài đặt"
			>
				<div className="sidebar-top">
					<button
						type="button"
						className="apple-ib"
						aria-label="Quay lại note"
						onClick={onBack}
					>
						<ChevronLeft size={16} />
					</button>
					<span className="toolbar-subtitle" style={{ fontWeight: 600 }}>
						Cài đặt
					</span>
				</div>
				<div className="sidebar-search-wrap">
					<label className="apple-search">
						<Search size={13} />
						<input
							type="search"
							aria-label="Tìm cài đặt"
							placeholder="Tìm cài đặt"
							value={search}
							onChange={(e) => setSearch(e.target.value)}
						/>
					</label>
				</div>
				<div className="settings-identity">
					<span className="brand-squircle lg">
						<AudioLines size={20} />
					</span>
					<div>
						<strong>LiveHub</strong>
						<small>{isG4 ? "Gemini 4 · Đầy đủ" : "Gemini 3.5 Preview"}</small>
					</div>
				</div>
				<nav className="settings-nav" aria-label="Mục cài đặt">
					{visibleCats.map((cat) => (
						<button
							key={cat.id}
							type="button"
							className="settings-cat-btn"
							data-active={category === cat.id}
							onClick={() => setCategory(cat.id)}
						>
							<span className="cat-tile" style={{ background: cat.color }}>
								<CategoryIcon id={cat.id} />
							</span>
							{cat.label}
						</button>
					))}
				</nav>
			</aside>

			<main className="settings-main">
				<header className="apple-toolbar">
					<button
						type="button"
						className="apple-ib"
						aria-label="Quay lại phiên"
						onClick={onBack}
					>
						<ChevronLeft size={16} />
					</button>
					<div className="toolbar-title">{activeCat.label}</div>
					<div className="toolbar-spacer" />
					<button
						type="button"
						className="apple-ib"
						aria-label="Đổi giao diện sáng tối"
						onClick={onToggleTheme}
					>
						{resolvedTheme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
					</button>
				</header>

				<div className="settings-scroll">
					{category === "provider" && (
						<>
							<div className="apple-grp">
								<div className="apple-r">
									<span className="apple-r-label">Provider</span>
									<select
										className="apple-pop"
										aria-label="Provider"
										disabled={disabled || !providers.length}
										value={value.provider}
										onChange={(e) => {
											const selected = providers.find(
												(p) => p.id === e.target.value,
											);
											const first = selected?.models[0];
											if (selected && first)
												change({
													...value,
													provider: selected.id,
													model: first.id,
												});
										}}
									>
										{!providers.length && (
											<option value={value.provider}>{value.provider}</option>
										)}
										{providers.map((p) => (
											<option value={p.id} key={p.id}>
												{p.label}
											</option>
										))}
									</select>
								</div>

								{value.provider === "gateway" ? (
									<>
										<div className="apple-r">
											<span className="apple-r-label">Model ID</span>
											<input
												className="apple-input"
												type="text"
												disabled={disabled}
												value={value.model}
												onChange={(e) =>
													change({ ...value, model: e.target.value })
												}
											/>
										</div>
										<div className="apple-r">
											<span className="apple-r-label">
												Endpoint Gemini Live (WebSocket)
											</span>
											<input
												className="apple-input"
												type="url"
												disabled={disabled}
												placeholder="wss://gateway.example.com/ws/…"
												value={value.gatewayUrl}
												onChange={(e) =>
													change({
														...value,
														gatewayUrl: e.target.value.trim(),
													})
												}
											/>
										</div>
										<div className="apple-r">
											<span className="apple-r-label">Xác thực</span>
											<select
												className="apple-pop"
												disabled={disabled}
												value={value.gatewayAuth}
												onChange={(e) =>
													change({
														...value,
														gatewayAuth: e.target.value as GatewayAuth,
													})
												}
											>
												<option value="bearer">Authorization: Bearer</option>
												<option value="googleHeader">x-goog-api-key</option>
												<option value="query">Query: key</option>
											</select>
										</div>
									</>
								) : (
									<div className="apple-r">
										<span className="apple-r-label">Model</span>
										<select
											className="apple-pop"
											aria-label="Model"
											disabled={disabled || !providers.length}
											value={value.model}
											onChange={(e) =>
												change({ ...value, model: e.target.value })
											}
										>
											{!models.some((m) => m.id === value.model) && (
												<option value={value.model}>{value.model}</option>
											)}
											{models.map((m) => (
												<option value={m.id} key={m.id}>
													{m.label}
												</option>
											))}
										</select>
									</div>
								)}
								<div className="apple-r">
									<span className="apple-r-label">Gói tính năng</span>
									<span className="apple-r-value">
										{isG4 ? "Gemini 4 · Đầy đủ" : "3.5 Preview"}
									</span>
								</div>
							</div>

							<div className="apple-sh">Xác thực</div>
							<div className="apple-grp">
								<div className="apple-r">
									<span
										style={{ display: "flex", alignItems: "center", gap: 8 }}
									>
										<KeyRound size={15} /> API key
									</span>
									<span
										style={{ display: "flex", alignItems: "center", gap: 10 }}
									>
										<span className="apple-r-value">
											{dirty
												? "Lưu cài đặt trước khi quản lý key"
												: credential
													? keyLabel[credential]
													: "Chưa kiểm tra"}
										</span>
										<button
											type="button"
											className="apple-pop"
											disabled={disabled || dirty}
											onClick={onKey}
										>
											Quản lý API key…
										</button>
									</span>
								</div>
							</div>
							<div className="apple-note">
								Key được lưu trong {LOCAL_STORE_NAME} (không mã hóa).
							</div>
						</>
					)}

					{category === "gemini" && (
						<GeminiSettingsSection
							value={value}
							change={change}
							disabled={disabled}
						/>
					)}

					{category === "audio" && (
						<AudioSettingsSection
							value={value}
							change={change}
							apps={apps}
							devices={devices}
							disabled={disabled}
							refresh={refresh}
						/>
					)}

					{category === "connection" && (
						<ConnectionSettingsSection
							value={value}
							change={change}
							disabled={disabled}
						/>
					)}

					{category === "system" && (
						<>
							<div className="apple-grp">
								<div className="apple-r">
									<span className="apple-r-label">Giao diện</span>
									<fieldset
										className="apple-seg"
										aria-label="Chọn giao diện"
										style={{ border: 0, margin: 0 }}
									>
										{(
											[
												["system", "Theo hệ thống"],
												["light", "Sáng"],
												["dark", "Tối"],
											] as const
										).map(([id, label]) => (
											<button
												key={id}
												type="button"
												aria-pressed={theme === id}
												className="apple-seg-btn"
												onClick={() => onTheme(id)}
											>
												{label}
											</button>
										))}
									</fieldset>
								</div>
							</div>

							<div className="apple-sh">Quyền hệ thống</div>
							<div className="apple-grp">
								<div className="apple-r">
									<span className="apple-r-label">
										{IS_MAC
											? "Quyền ghi màn hình và âm thanh hệ thống"
											: "Thu âm hệ thống (WASAPI Process Loopback)"}
										<span className="apple-r-sub">
											{IS_MAC
												? "Cần thiết để thu âm từ ứng dụng đang phát trên macOS."
												: "Windows không yêu cầu cấp quyền ghi màn hình."}
										</span>
									</span>
									<span
										style={{ display: "flex", alignItems: "center", gap: 10 }}
									>
										<span
											className="apple-r-value"
											style={{
												color:
													authorized === true || !IS_MAC
														? "var(--green)"
														: authorized === false
															? "var(--warn)"
															: "var(--t2)",
												fontWeight: 600,
											}}
										>
											{!IS_MAC
												? "Sẵn sàng"
												: authorized === true
													? "Đã cấp"
													: authorized === false
														? "Chưa cấp"
														: "Chưa kiểm tra"}
										</span>
										<button
											type="button"
											className="apple-pop"
											onClick={onPermission}
										>
											{IS_MAC
												? `Mở cài đặt ${OS_NAME}…`
												: "Mở cài đặt âm thanh…"}
										</button>
									</span>
								</div>
							</div>
						</>
					)}
				</div>

				<footer className="settings-footer">
					{dirty && (
						<button
							type="button"
							className="apple-btn secondary"
							disabled={disabled}
							onClick={onDiscard}
						>
							Hoàn tác
						</button>
					)}
					<button
						type="button"
						className="apple-btn secondary"
						disabled={disabled}
						onClick={() =>
							change({
								...DEFAULT_SETTINGS,
								sourceApp: value.sourceApp,
								outputDevice: value.outputDevice,
							})
						}
					>
						Khôi phục mặc định
					</button>
					<button
						type="button"
						className="apple-btn primary"
						disabled={disabled || !dirty}
						onClick={onSave}
					>
						Lưu cài đặt
					</button>
				</footer>
			</main>
		</div>
	);
}
