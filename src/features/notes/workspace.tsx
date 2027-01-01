import {
	AlertTriangle,
	ArrowDown,
	AudioLines,
	Check,
	Copy,
	Languages,
	List,
	Lock,
	Moon,
	PanelLeft,
	PanelRight,
	Play,
	RefreshCw,
	Search,
	Settings2,
	Square,
	Sun,
	Trash2,
	X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import {
	type AudioMetrics,
	commands,
	type NoteRef,
	type SessionMode,
	type SessionStatus,
	type Settings_Serialize,
} from "../../bindings";
import { errorText, value } from "../../ipc";
import { MOD_KEY, SUPPORTS_CAPTIONS_OVERLAY } from "../../lib/platform";
import {
	audioModeShortLabel,
	languageShortLabel,
	shortModelLabel,
	voiceShortLabel,
} from "../settings/catalog";
import type { Transcript } from "../subtitles/transcript";

function dateOf(note: NoteRef) {
	return new Date(Number(note.createdAt));
}

function titleOf(note: NoteRef) {
	return `${note.mode === "record" ? "Ghi âm" : "Phiên"} ${dateOf(note).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" })}`;
}

function groupLabel(d: Date): string {
	const now = new Date();
	const startOfToday = new Date(
		now.getFullYear(),
		now.getMonth(),
		now.getDate(),
	).getTime();
	const startOfDay = new Date(
		d.getFullYear(),
		d.getMonth(),
		d.getDate(),
	).getTime();
	const diffDays = Math.round((startOfToday - startOfDay) / 86_400_000);
	if (diffDays <= 0) return "Hôm nay";
	if (diffDays === 1) return "Hôm qua";
	return `${d.getDate()} tháng ${d.getMonth() + 1}`;
}

function words(transcript: Transcript) {
	return transcript.final
		.map(({ text }) => text)
		.concat(transcript.pending)
		.filter(Boolean)
		.join(" ")
		.split(/\s+/)
		.filter(Boolean).length;
}

function timestamp(ms: number) {
	const seconds = Math.max(0, Math.floor(ms / 1000));
	const parts = [Math.floor(seconds / 60) % 60, seconds % 60];
	if (seconds >= 3600) parts.unshift(Math.floor(seconds / 3600));
	return parts.map((part) => String(part).padStart(2, "0")).join(":");
}

function formatTranscript(transcript: Transcript): string {
	const lines = transcript.final.map(({ text, offsetMs }) =>
		offsetMs !== null ? `[${timestamp(offsetMs)}] ${text}` : text,
	);
	if (transcript.pending.trim()) {
		lines.push(
			transcript.pendingMs !== null
				? `[${timestamp(transcript.pendingMs)}] ${transcript.pending.trim()}`
				: transcript.pending.trim(),
		);
	}
	return lines.join("\n");
}

function dbToPercent(db: number): number {
	return Math.max(0, Math.min(100, Math.round(((db + 60) / 60) * 100)));
}

function Elapsed({ start }: { start: string }) {
	const [now, setNow] = useState(Date.now);
	useEffect(() => {
		const timer = window.setInterval(() => setNow(Date.now()), 1000);
		return () => window.clearInterval(timer);
	}, []);
	return <span>{timestamp(now - Number(start))}</span>;
}

const BAR_WEIGHTS = [0.45, 0.72, 0.95, 0.62, 0.85, 1, 0.56, 0.78, 0.42, 0.68];

function LevelMeter({ db }: { db: number }) {
	const pct = dbToPercent(db) / 100;
	return (
		<span className="level-meter" role="img" aria-label="Mức âm thanh nguồn">
			{BAR_WEIGHTS.map((weight, idx) => {
				const h = Math.max(3, Math.round(3 + pct * weight * 13));
				return (
					<span
						key={weight}
						className="level-bar"
						style={{
							height: `${h}px`,
							opacity: pct > 0.03 ? 0.95 : 0.35,
							transitionDelay: `${idx * 8}ms`,
						}}
					/>
				);
			})}
		</span>
	);
}

type PairedRow = {
	id: string;
	time: number | null;
	src: string;
	dst: string;
};

function buildPairs(source: Transcript, output: Transcript): PairedRow[] {
	const max = Math.max(source.final.length, output.final.length);
	const rows: PairedRow[] = [];
	for (let i = 0; i < max; i++) {
		const s = source.final[i];
		const o = output.final[i];
		rows.push({
			id: `${s?.id ?? "n"}-${o?.id ?? "n"}-${i}`,
			time: o?.offsetMs ?? s?.offsetMs ?? null,
			src: s?.text ?? "",
			dst: o?.text ?? "",
		});
	}
	return rows;
}

export function NoteWorkspace({
	list,
	selected,
	select,
	onDelete,
	onReconnect,
	onToggleSession,
	onModeChange,
	onToggleCaptions,
	canToggleCaptions,
	onOpenSettings,
	onOpenLogs,
	onToggleTheme,
	onLiveGain,
	resolvedTheme,
	mode,
	pending,
	active,
	anyActive,
	liveNoteId,
	status,
	metrics,
	liveGain,
	errorBadgeCount,
	currentSettings,
	source,
	output,
	loading,
	error,
}: {
	list: NoteRef[];
	selected: NoteRef | null;
	select: (id: string) => void;
	onDelete: (id: string) => Promise<void>;
	onReconnect: () => void;
	onToggleSession: () => void;
	onModeChange: (mode: SessionMode) => void;
	onToggleCaptions: () => void;
	canToggleCaptions: boolean;
	onOpenSettings: () => void;
	onOpenLogs: () => void;
	onToggleTheme: () => void;
	onLiveGain: (gain: number) => void;
	resolvedTheme: "light" | "dark";
	mode: SessionMode;
	pending: boolean;
	active: boolean;
	anyActive: boolean;
	liveNoteId: string | null;
	status: SessionStatus;
	metrics: AudioMetrics;
	liveGain: number;
	errorBadgeCount: number;
	currentSettings: Settings_Serialize;
	source: Transcript;
	output: Transcript;
	loading: boolean;
	error: string;
}) {
	const [tab, setTab] = useState<"output" | "source" | "both">("both");
	const [query, setQuery] = useState("");
	const [sidebarOpen, setSidebarOpen] = useState(true);
	const [inspectorOpen, setInspectorOpen] = useState(true);
	const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
	const [stickToBottom, setStickToBottom] = useState(true);
	const scrollRef = useRef<HTMLDivElement>(null);

	const filtered = useMemo(() => {
		const needle = query.trim().toLowerCase();
		if (!needle) return list;
		return list.filter((note) => {
			const haystack = [
				titleOf(note),
				dateOf(note).toLocaleDateString("vi-VN"),
				shortModelLabel(note.model),
				note.model,
				note.targetLanguage,
				languageShortLabel(note.targetLanguage),
				note.mode,
			]
				.join(" ")
				.toLowerCase();
			return haystack.includes(needle);
		});
	}, [list, query]);

	const grouped = useMemo(() => {
		const groups: { name: string; items: NoteRef[] }[] = [];
		for (const item of filtered) {
			const label = groupLabel(dateOf(item));
			const last = groups.at(-1);
			if (last && last.name === label) {
				last.items.push(item);
			} else {
				groups.push({ name: label, items: [item] });
			}
		}
		return groups;
	}, [filtered]);

	const pairs = useMemo(() => buildPairs(source, output), [source, output]);

	const scrollSignature = `${output.final.length}:${output.pending.length}:${source.final.length}:${source.pending.length}`;
	useEffect(() => {
		if (!active || !stickToBottom || !scrollSignature) return;
		const el = scrollRef.current;
		if (!el) return;
		el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
	}, [active, stickToBottom, scrollSignature]);

	function handleScroll() {
		const el = scrollRef.current;
		if (!el) return;
		setStickToBottom(el.scrollHeight - el.scrollTop - el.clientHeight < 64);
	}

	function scrollToBottom() {
		const el = scrollRef.current;
		if (!el) return;
		setStickToBottom(true);
		el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
	}

	async function copyCurrent() {
		let text = "";
		if (tab === "output") {
			text = formatTranscript(output);
		} else if (tab === "source") {
			text = formatTranscript(source);
		} else {
			const parts = [];
			const src = formatTranscript(source);
			const out = formatTranscript(output);
			if (src) parts.push(`## Bản chép lời\n${src}`);
			if (out) parts.push(`## Bản dịch\n${out}`);
			text = parts.join("\n\n");
		}
		if (!text.trim()) {
			toast.error("Chưa có nội dung để sao chép");
			return;
		}
		try {
			await navigator.clipboard.writeText(text);
			toast.success("Đã sao chép vào clipboard");
		} catch {
			toast.error("Không sao chép được vào clipboard");
		}
	}

	async function confirmDelete(id: string) {
		await onDelete(id);
		setConfirmDeleteId(null);
	}

	const inputDb = metrics.inputDb ?? -60;
	const outputDb = metrics.outputDb ?? -60;
	const hasContent =
		output.final.length > 0 ||
		!!output.pending ||
		source.final.length > 0 ||
		!!source.pending;
	const showReadyStage =
		!error && !loading && !hasContent && selected?.mode !== "record";

	const headerTitle = selected ? titleOf(selected) : "LiveHub";
	const headerMeta = selected
		? `${dateOf(selected).toLocaleDateString("vi-VN")} · ${shortModelLabel(selected.model)} · ${languageShortLabel(selected.targetLanguage)}`
		: `${shortModelLabel(currentSettings.model)} · ${languageShortLabel(currentSettings.targetLanguage)} · ${voiceShortLabel(currentSettings.dubVoice, currentSettings.customVoiceName)}`;

	const statusLabel =
		status.phase === "reconnecting"
			? `Kết nối lại${status.reconnectAttempt ? ` (${status.reconnectAttempt})` : ""}`
			: status.phase === "connecting"
				? "Đang kết nối…"
				: status.phase === "stopping"
					? "Đang dừng…"
					: status.phase === "failed"
						? "Có lỗi"
						: "Sẵn sàng";

	return (
		<div className="app-frame">
			{sidebarOpen && (
				<aside className="apple-sidebar" aria-label="Danh sách phiên">
					<div className="sidebar-top">
						<span className="brand-inline">
							<span className="brand-squircle">
								<AudioLines size={13} />
							</span>
							LiveHub
						</span>
						<div className="toolbar-spacer" />
						<button
							type="button"
							className="apple-ib"
							aria-label="Ẩn thanh bên"
							onClick={() => setSidebarOpen(false)}
						>
							<PanelLeft size={16} />
						</button>
					</div>
					<div className="sidebar-search-wrap">
						<label className="apple-search">
							<Search size={13} />
							<input
								type="search"
								aria-label="Tìm phiên"
								placeholder="Tìm phiên"
								value={query}
								onChange={(e) => setQuery(e.target.value)}
							/>
						</label>
					</div>
					<div className="sidebar-scroll">
						{!grouped.length && (
							<p className="sidebar-empty">
								{list.length ? "Không tìm thấy phiên phù hợp" : "Chưa có phiên"}
							</p>
						)}
						{grouped.map((group) => (
							<div key={group.name}>
								<div className="sidebar-section-label">{group.name}</div>
								{group.items.map((note) => {
									const isSelected = selected?.id === note.id;
									const isLiveNote = note.id === liveNoteId;
									const isConfirming = confirmDeleteId === note.id;
									return (
										<div
											key={note.id}
											className="sidebar-item-wrap"
											data-selected={isSelected}
										>
											<button
												type="button"
												className="apple-row"
												aria-current={isSelected ? "true" : undefined}
												onClick={() => {
													setConfirmDeleteId(null);
													select(note.id);
												}}
											>
												<span className="apple-row-icon">
													{isLiveNote ? (
														<span className="rec-dot sm" />
													) : note.mode === "record" ? (
														<AudioLines size={14} />
													) : (
														<Languages size={14} />
													)}
												</span>
												<span className="apple-row-body">
													<span className="apple-row-title">
														{titleOf(note)}
													</span>
													<span className="apple-row-meta">
														{isLiveNote ? (
															<>
																Đang dịch · <Elapsed start={note.createdAt} />
															</>
														) : (
															`${dateOf(note).toLocaleDateString("vi-VN")}${
																note.mode !== "record"
																	? ` · ${shortModelLabel(note.model)} · ${note.targetLanguage.toUpperCase()}`
																	: " · WAV"
															}`
														)}
													</span>
												</span>
											</button>
											{!isLiveNote && (
												<div className="sidebar-item-actions">
													{isConfirming ? (
														<>
															<button
																type="button"
																className="row-action-btn danger"
																aria-label={`Xác nhận xóa ${titleOf(note)}`}
																onClick={() => void confirmDelete(note.id)}
															>
																<Check size={13} />
															</button>
															<button
																type="button"
																className="row-action-btn"
																aria-label="Hủy xóa"
																onClick={() => setConfirmDeleteId(null)}
															>
																<X size={13} />
															</button>
														</>
													) : (
														<button
															type="button"
															className="row-action-btn danger"
															aria-label={`Xóa ${titleOf(note)}`}
															title="Xóa note"
															onClick={() => setConfirmDeleteId(note.id)}
														>
															<Trash2 size={13} />
														</button>
													)}
												</div>
											)}
										</div>
									);
								})}
							</div>
						))}
					</div>
					<div className="sidebar-footer">
						<Lock size={12} /> Lưu trên máy · {list.length} phiên
					</div>
				</aside>
			)}

			<main className="apple-main">
				<header className="apple-toolbar">
					{!sidebarOpen && (
						<button
							type="button"
							className="apple-ib"
							aria-label="Hiện thanh bên"
							onClick={() => setSidebarOpen(true)}
						>
							<PanelLeft size={16} />
						</button>
					)}
					<div className="toolbar-title-block">
						<div className="toolbar-title">{headerTitle}</div>
						<div className="toolbar-subtitle">{headerMeta}</div>
					</div>
					<div className="toolbar-spacer" />

					{anyActive ? (
						<>
							<span className="status-pill">
								<span
									className={status.phase === "live" ? "rec-dot" : "status-dot"}
									data-phase={status.phase}
								/>
								<strong>
									{status.phase === "live"
										? mode === "record"
											? "Đang ghi âm"
											: "Đang dịch"
										: statusLabel}
									{status.phase === "live" && liveNoteId && selected ? (
										<>
											{" · "}
											<Elapsed start={selected.createdAt} />
										</>
									) : null}
								</strong>
							</span>
							{mode !== "record" && <LevelMeter db={inputDb} />}
							{status.latencyMs != null && (
								<span className="toolbar-latency">
									{currentSettings.audioMode === "captionsOnly"
										? "Phụ đề đầu tiên"
										: "Độ trễ"}{" "}
									{status.latencyMs} ms
								</span>
							)}
						</>
					) : (
						<span className="status-pill">
							<span className="status-dot" data-phase={status.phase} />
							<span>{statusLabel}</span>
						</span>
					)}

					<select
						className="apple-pop"
						aria-label="Chế độ phiên"
						disabled={anyActive || pending}
						value={mode}
						onChange={(e) => onModeChange(e.target.value as SessionMode)}
					>
						<option value="translate">Chỉ dịch</option>
						<option value="translateRecord">Dịch + ghi âm</option>
						<option value="record">Chỉ ghi âm</option>
					</select>

					{SUPPORTS_CAPTIONS_OVERLAY && mode !== "record" && (
						<button
							type="button"
							className="apple-pop"
							aria-pressed={currentSettings.audioMode === "captionsOnly"}
							disabled={!canToggleCaptions || anyActive || pending}
							title="Dừng phiên trước khi đổi chế độ"
							onClick={onToggleCaptions}
						>
							{currentSettings.audioMode === "captionsOnly"
								? "✓ Phụ đề nổi"
								: "Phụ đề nổi"}
						</button>
					)}

					{status.phase === "reconnecting" && (
						<button
							type="button"
							className="apple-btn secondary"
							onClick={onReconnect}
						>
							<RefreshCw size={12} /> Thử lại
						</button>
					)}

					<button
						type="button"
						className={`apple-btn ${anyActive ? "danger" : "primary"}`}
						disabled={pending || status.phase === "stopping"}
						onClick={onToggleSession}
					>
						{anyActive ? (
							<>
								<Square size={11} fill="currentColor" /> Dừng
							</>
						) : (
							<>
								<Play size={11} fill="currentColor" />{" "}
								{mode === "record" ? "Ghi âm" : "Bắt đầu dịch"}
							</>
						)}
					</button>

					<span className="toolbar-divider" />

					<button
						type="button"
						className="apple-ib"
						data-active={inspectorOpen}
						aria-label="Hiện bảng thông số"
						title="Thông số trực tiếp"
						onClick={() => setInspectorOpen((v) => !v)}
					>
						<PanelRight size={16} />
					</button>
					<button
						type="button"
						className="apple-ib"
						aria-label="Nhật ký request"
						title={`Nhật ký request (${MOD_KEY}L)`}
						onClick={onOpenLogs}
					>
						<List size={16} />
						{errorBadgeCount > 0 && (
							<span className="ib-badge">
								{errorBadgeCount > 99 ? "99+" : errorBadgeCount}
							</span>
						)}
					</button>
					<button
						type="button"
						className="apple-ib"
						aria-label="Đổi giao diện sáng tối"
						title={resolvedTheme === "dark" ? "Chế độ sáng" : "Chế độ tối"}
						onClick={onToggleTheme}
					>
						{resolvedTheme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
					</button>
					<button
						type="button"
						className="apple-ib"
						aria-label="Cài đặt"
						title={`Cài đặt (${MOD_KEY},)`}
						onClick={onOpenSettings}
					>
						<Settings2 size={16} />
					</button>
				</header>

				<nav className="apple-subbar" aria-label="Nội dung phiên">
					<span />
					<div className="apple-seg" role="tablist" aria-label="Chế độ xem">
						{(
							[
								["output", "Bản dịch"],
								["source", "Bản chép lời"],
								["both", "Cả hai"],
							] as const
						).map(([id, label]) => (
							<button
								key={id}
								type="button"
								role="tab"
								aria-selected={tab === id}
								className="apple-seg-btn"
								onClick={() => setTab(id)}
							>
								{label}
							</button>
						))}
					</div>
					<div className="subbar-right">
						{hasContent && selected?.mode !== "record" && (
							<button
								type="button"
								className="apple-pop"
								onClick={() => void copyCurrent()}
							>
								<Copy size={12} /> Sao chép
							</button>
						)}
						{selected &&
							(selected.mode === "record" ||
								selected.mode === "translateRecord") && (
								<button
									type="button"
									className="apple-pop"
									disabled={active}
									onClick={() =>
										void value(commands.openRecording(selected.id)).catch((e) =>
											toast.error(errorText(e)),
										)
									}
								>
									<AudioLines size={12} /> {active ? "Đang ghi…" : "Mở WAV"}
								</button>
							)}
					</div>
				</nav>

				<div className="workspace-body">
					<div className="transcript-pane">
						{status.phase === "reconnecting" && (
							<div className="reconnect-banner" role="status">
								<AlertTriangle size={15} />
								<span>
									Đang kết nối lại
									{status.reconnectAttempt
										? ` (lần ${status.reconnectAttempt})`
										: ""}
									{status.detail ? ` — ${status.detail}` : ""}
								</span>
								<button
									type="button"
									className="apple-pop"
									onClick={onReconnect}
								>
									<RefreshCw size={12} /> Thử lại ngay
								</button>
							</div>
						)}

						{error ? (
							<div className="transcript-scroll">
								<p className="error-box" role="alert">
									{error}
								</p>
							</div>
						) : selected?.mode === "record" ? (
							<div className="ready-stage">
								<div className="brand-squircle hero">
									<AudioLines size={32} />
								</div>
								<div className="ready-text">
									<h2>{active ? "Đang ghi âm nguồn" : "Bản ghi âm cục bộ"}</h2>
									<p>
										{active
											? "Âm thanh nguồn được lưu trực tiếp trên máy. Dừng phiên để nghe lại."
											: "File WAV PCM 16-bit lưu trên máy, không gửi tới provider."}
									</p>
								</div>
							</div>
						) : loading ? (
							<div className="ready-stage">
								<p className="toolbar-subtitle">Đang tải nội dung phiên…</p>
							</div>
						) : showReadyStage ? (
							<div className="ready-stage">
								<div className="brand-squircle hero">
									<AudioLines size={32} />
								</div>
								<div className="ready-text">
									<h2>Chưa có nội dung</h2>
									<p>
										Bấm Bắt đầu dịch ({MOD_KEY}R) để dịch âm thanh đang phát
										trên máy. Bản dịch và bản chép lời sẽ hiện ở đây.
									</p>
								</div>
								<div className="apple-grp ready-card">
									<div className="apple-r compact">
										<span>Provider</span>
										<span className="apple-r-value">
											{shortModelLabel(currentSettings.model)} Live Translate
										</span>
									</div>
									<div className="apple-r compact">
										<span>Ngôn ngữ đích</span>
										<span className="apple-r-value">
											{languageShortLabel(currentSettings.targetLanguage)}
										</span>
									</div>
									<div className="apple-r compact">
										<span>Giọng dịch</span>
										<span className="apple-r-value">
											{voiceShortLabel(
												currentSettings.dubVoice,
												currentSettings.customVoiceName,
											)}
										</span>
									</div>
									<div className="apple-r compact">
										<span>Âm thanh</span>
										<span className="apple-r-value">
											{currentSettings.sourceApp
												? "Ứng dụng đã chọn"
												: "Toàn hệ thống"}{" "}
											· {audioModeShortLabel(currentSettings.audioMode)}
										</span>
									</div>
								</div>
								<button
									type="button"
									className="ready-link"
									onClick={onOpenSettings}
								>
									Sửa trong Cài đặt…
								</button>
							</div>
						) : (
							<div
								ref={scrollRef}
								onScroll={handleScroll}
								className="transcript-scroll"
							>
								{tab === "both"
									? pairs.map((row) => (
											<div key={row.id} className="seg-row">
												<span className="seg-time">
													{row.time !== null ? timestamp(row.time) : ""}
												</span>
												<div>
													{row.src && <div className="seg-src">{row.src}</div>}
													{row.dst && <div className="seg-dst">{row.dst}</div>}
												</div>
											</div>
										))
									: (tab === "output" ? output : source).final.map((seg) => (
											<div key={seg.id} className="seg-row">
												<span className="seg-time">
													{seg.offsetMs !== null ? timestamp(seg.offsetMs) : ""}
												</span>
												<div className="seg-dst">{seg.text}</div>
											</div>
										))}

								{(output.pending || source.pending) && (
									<div className="seg-live-row">
										<span className="seg-time live">
											{active ? "Trực tiếp" : ""}
										</span>
										<div>
											{tab !== "output" && source.pending && (
												<div className="seg-src">{source.pending}</div>
											)}
											{tab !== "source" && output.pending && (
												<div className="seg-live-dst">
													{output.pending}
													{active && <span className="live-caret" />}
												</div>
											)}
										</div>
									</div>
								)}
							</div>
						)}

						{active && !stickToBottom && (
							<button
								type="button"
								className="scroll-latest-pill"
								onClick={scrollToBottom}
							>
								<ArrowDown size={13} /> Cuộn xuống mới nhất
							</button>
						)}
					</div>

					{inspectorOpen && (
						<aside className="apple-inspector" aria-label="Thông số trực tiếp">
							<div className="insp-section-title">Tín hiệu</div>
							<div>
								<div className="meter-label">
									<span>Nguồn</span>
									<span>{Math.round(inputDb)} dB</span>
								</div>
								<div className="meter-track">
									<div
										className="meter-fill green"
										style={{ width: `${dbToPercent(inputDb)}%` }}
									/>
								</div>
							</div>
							<div>
								<div className="meter-label">
									<span>Tiếng dịch</span>
									<span>{Math.round(outputDb)} dB</span>
								</div>
								<div className="meter-track">
									<div
										className="meter-fill blue"
										style={{ width: `${dbToPercent(outputDb)}%` }}
									/>
								</div>
							</div>

							<div className="insp-section-title">Kết nối</div>
							<div className="apple-grp">
								<div className="apple-r compact">
									<span>
										{currentSettings.audioMode === "captionsOnly"
											? "Phụ đề đầu tiên"
											: "Độ trễ"}
									</span>
									<span className="mono">
										{status.latencyMs != null ? `${status.latencyMs} ms` : "—"}
									</span>
								</div>
								<div className="apple-r compact">
									<span>Jitter buffer</span>
									<span className="mono">
										{currentSettings.jitterBufferMs} ms
									</span>
								</div>
								<div className="apple-r compact">
									<span>Đệm phát</span>
									<span className="mono">{metrics.bufferedMs} ms</span>
								</div>
								<div className="apple-r compact">
									<span>Hụt gói</span>
									<span className="mono">{metrics.underruns}</span>
								</div>
								<div className="apple-r compact">
									<span>Trạng thái</span>
									<span
										style={{
											color:
												status.phase === "live"
													? "var(--green)"
													: status.phase === "reconnecting"
														? "var(--warn)"
														: status.phase === "failed"
															? "var(--red)"
															: "var(--t2)",
											fontWeight: 600,
										}}
									>
										{status.phase === "live"
											? "Ổn định"
											: status.phase === "reconnecting"
												? "Kết nối lại"
												: status.phase === "failed"
													? "Lỗi"
													: "Chờ"}
									</span>
								</div>
							</div>

							<div className="insp-section-title">Phát</div>
							<div>
								<div className="meter-label">
									<label htmlFor="insp-vol">Âm lượng bản dịch</label>
									<span>{Math.round(liveGain * 100)}%</span>
								</div>
								<input
									id="insp-vol"
									type="range"
									min="0"
									max="1"
									step="0.05"
									className="insp-slider"
									value={liveGain}
									disabled={currentSettings.audioMode === "captionsOnly"}
									onChange={(e) => onLiveGain(Number(e.target.value))}
								/>
							</div>
							<div className="insp-meta">
								Giọng:{" "}
								{voiceShortLabel(
									currentSettings.dubVoice,
									currentSettings.customVoiceName,
								)}
								<br />
								Chế độ: {audioModeShortLabel(currentSettings.audioMode)}
							</div>
						</aside>
					)}
				</div>

				<footer className="apple-footer">
					{selected?.mode === "record" ? (
						<span>WAV · PCM 16-bit</span>
					) : (
						<>
							<span>Bản dịch · {words(output)} từ</span>
							<span>Bản chép lời · {words(source)} từ</span>
							<span className="mono">
								{selected?.model ?? currentSettings.model}
							</span>
						</>
					)}
					<span className="right">
						{active ? "Lưu tự động" : "Lưu trên máy"}
					</span>
				</footer>
			</main>
		</div>
	);
}
