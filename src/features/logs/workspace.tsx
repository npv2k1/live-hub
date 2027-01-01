import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
	ChevronLeft,
	Copy,
	Download,
	Moon,
	Pause,
	Play,
	Search,
	Sun,
	Trash2,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import {
	type CredentialSource,
	commands,
	type LogLevel,
	type RequestLogEntry,
	type SessionStatus,
} from "../../bindings";
import { errorText, value } from "../../ipc";
import { LOCAL_STORE_SHORT } from "../../lib/platform";
import { useSession } from "../session/store";

type FilterMode = "all" | "up" | "down" | "err";

const LEVEL_LABEL: Record<LogLevel, string> = {
	ok: "OK",
	warn: "Cảnh báo",
	err: "Lỗi",
};

function formatClock(timestampMs: string): string {
	const d = new Date(Number(timestampMs));
	if (Number.isNaN(d.getTime())) return "--:--:--.---";
	const hh = String(d.getHours()).padStart(2, "0");
	const mm = String(d.getMinutes()).padStart(2, "0");
	const ss = String(d.getSeconds()).padStart(2, "0");
	const ms = String(d.getMilliseconds()).padStart(3, "0");
	return `${hh}:${mm}:${ss}.${ms}`;
}

function formatSessionTitle(startedAt: string, fallback: string): string {
	const d = new Date(Number(startedAt));
	if (Number.isNaN(d.getTime())) return fallback;
	return `Phiên ${d.toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" })}`;
}

function formatSize(bytes: number): string {
	if (bytes === 0) return "—";
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 * 1024)
		return `${(bytes / 1024).toFixed(1).replace(".", ",")} KB`;
	return `${(bytes / (1024 * 1024)).toFixed(2).replace(".", ",")} MB`;
}

export function RequestLogWorkspace({
	status,
	credential,
	resolvedTheme,
	onToggleTheme,
	onBack,
}: {
	status: SessionStatus;
	credential: CredentialSource | null;
	resolvedTheme: "light" | "dark";
	onToggleTheme: () => void;
	onBack: () => void;
}) {
	const client = useQueryClient();
	const { liveLogs, logPaused, setLogPaused, clearLiveLogs, clearErrorBadge } =
		useSession();
	const [selectedSession, setSelectedSession] = useState<string | null>(null);
	const [filter, setFilter] = useState<FilterMode>("all");
	const [search, setSearch] = useState("");
	const [selectedEntryId, setSelectedEntryId] = useState<number | null>(null);

	useEffect(() => {
		clearErrorBadge();
	}, [clearErrorBadge]);

	const snapshot = useQuery({
		queryKey: ["request-logs", selectedSession],
		queryFn: () => commands.getRequestLogs(selectedSession),
		refetchInterval: logPaused ? false : 2500,
		retry: false,
	});

	const sessions = snapshot.data?.sessions ?? [];
	const activeSessionId = selectedSession ?? sessions[0]?.sessionId ?? null;
	const activeSession =
		sessions.find((s) => s.sessionId === activeSessionId) ?? null;

	const mergedEntries = useMemo(() => {
		const byId = new Map<number, RequestLogEntry>();
		for (const item of snapshot.data?.entries ?? []) {
			byId.set(item.id, item);
		}
		if (activeSessionId) {
			for (const item of liveLogs) {
				if (item.sessionId === activeSessionId) {
					byId.set(item.id, item);
				}
			}
		}
		return Array.from(byId.values()).sort((a, b) => a.id - b.id);
	}, [snapshot.data?.entries, liveLogs, activeSessionId]);

	const filtered = useMemo(() => {
		const needle = search.trim().toLowerCase();
		return mergedEntries.filter((entry) => {
			if (filter === "up" && entry.direction !== "up") return false;
			if (filter === "down" && entry.direction !== "down") return false;
			if (filter === "err" && entry.level === "ok") return false;
			if (!needle) return true;
			return (
				entry.kind.toLowerCase().includes(needle) ||
				entry.summary.toLowerCase().includes(needle) ||
				entry.payloadJson.toLowerCase().includes(needle)
			);
		});
	}, [mergedEntries, filter, search]);

	const currentEntry =
		filtered.find((e) => e.id === selectedEntryId) ?? filtered.at(-1) ?? null;

	async function handleClear() {
		try {
			await commands.clearRequestLogs(activeSessionId);
			clearLiveLogs();
			await client.invalidateQueries({ queryKey: ["request-logs"] });
			toast.success("Đã xóa nhật ký");
		} catch (e) {
			toast.error(errorText(e));
		}
	}

	async function handleExport() {
		try {
			const savedPath = await value(
				commands.exportRequestLogs(activeSessionId),
			);
			toast.success(`Đã xuất: ${savedPath}`);
		} catch (e) {
			toast.error(errorText(e));
		}
	}

	async function handleCopyJson() {
		if (!currentEntry) return;
		try {
			await navigator.clipboard.writeText(currentEntry.payloadJson);
			toast.success("Đã sao chép JSON");
		} catch {
			toast.error("Không sao chép được JSON");
		}
	}

	const wsLabel =
		status.phase === "live"
			? "đang mở"
			: status.phase === "reconnecting"
				? "đang kết nối lại"
				: status.phase === "connecting"
					? "đang kết nối"
					: "đã đóng";

	const keyText =
		credential === "localFile"
			? `${LOCAL_STORE_SHORT} (đã ẩn)`
			: credential === "environment"
				? "Biến môi trường (đã ẩn)"
				: `${LOCAL_STORE_SHORT} (đã ẩn)`;

	const bytesUp = activeSession?.bytesUp ?? 0;
	const bytesDown = activeSession?.bytesDown ?? 0;
	const errorCount =
		activeSession?.errorCount ??
		mergedEntries.filter((e) => e.level === "err").length;

	return (
		<div className="app-frame">
			<aside className="apple-sidebar log-side" aria-label="Phiên nhật ký">
				<div className="sidebar-top">
					<button
						type="button"
						className="apple-ib"
						aria-label="Quay lại phiên"
						onClick={onBack}
					>
						<ChevronLeft size={16} />
					</button>
					<span className="toolbar-subtitle" style={{ fontWeight: 600 }}>
						Nhật ký
					</span>
				</div>
				<div className="sidebar-scroll">
					<div className="sidebar-section-label">Phiên</div>
					{!sessions.length && (
						<p className="sidebar-empty">Chưa có sự kiện nào</p>
					)}
					{sessions.map((sess) => {
						const isSelected = sess.sessionId === activeSessionId;
						return (
							<div
								key={sess.sessionId}
								className="sidebar-item-wrap"
								data-selected={isSelected}
							>
								<button
									type="button"
									className="apple-row"
									style={{ alignItems: "center" }}
									onClick={() => {
										setSelectedSession(sess.sessionId);
										setSelectedEntryId(null);
									}}
								>
									<span className="apple-row-icon" style={{ marginTop: 0 }}>
										{sess.active && <span className="rec-dot" />}
									</span>
									<span className="apple-row-title" style={{ flex: 1 }}>
										{formatSessionTitle(sess.startedAt, sess.label)}
									</span>
									<span className="apple-row-meta">
										{sess.totalEvents.toLocaleString("vi-VN")}
									</span>
								</button>
							</div>
						);
					})}

					<div className="sidebar-section-label" style={{ marginTop: 14 }}>
						Kết nối
					</div>
					<div
						style={{
							padding: "0 8px",
							fontSize: 12,
							color: "var(--t2)",
							display: "flex",
							flexDirection: "column",
							gap: 4,
						}}
					>
						<span>WebSocket · {wsLabel}</span>
						<span>Đã nối lại {activeSession?.reconnectCount ?? 0} lần</span>
						<span>Key: {keyText}</span>
					</div>
				</div>
			</aside>

			<main className="apple-main">
				<header className="apple-toolbar">
					<button
						type="button"
						className="apple-ib"
						aria-label="Quay lại phiên"
						onClick={onBack}
					>
						<ChevronLeft size={16} />
					</button>
					<div className="toolbar-title-block">
						<div className="toolbar-title">Nhật ký request</div>
						<div className="toolbar-subtitle">
							{activeSession
								? `${formatSessionTitle(activeSession.startedAt, activeSession.label)} · ${activeSession.model}`
								: "Chưa chọn phiên"}
						</div>
					</div>
					<div className="toolbar-spacer" />

					<div className="apple-seg" role="tablist" aria-label="Lọc sự kiện">
						{(
							[
								["all", "Tất cả"],
								["up", "Gửi"],
								["down", "Nhận"],
								["err", "Lỗi"],
							] as const
						).map(([id, label]) => (
							<button
								key={id}
								type="button"
								role="tab"
								aria-selected={filter === id}
								className="apple-seg-btn"
								onClick={() => setFilter(id)}
							>
								{label}
							</button>
						))}
					</div>

					<label className="apple-search compact">
						<Search size={12} />
						<input
							type="search"
							aria-label="Lọc theo loại, nội dung"
							placeholder="Lọc theo loại, nội dung"
							value={search}
							onChange={(e) => setSearch(e.target.value)}
						/>
					</label>

					<button
						type="button"
						className="apple-ib"
						aria-label={logPaused ? "Tiếp tục cập nhật" : "Tạm dừng cập nhật"}
						title={logPaused ? "Tiếp tục cập nhật" : "Tạm dừng cập nhật"}
						onClick={() => setLogPaused(!logPaused)}
					>
						{logPaused ? <Play size={14} /> : <Pause size={14} />}
					</button>
					<button
						type="button"
						className="apple-ib"
						aria-label="Xóa nhật ký"
						title="Xóa nhật ký"
						onClick={() => void handleClear()}
					>
						<Trash2 size={15} />
					</button>
					<button
						type="button"
						className="apple-pop"
						disabled={!mergedEntries.length}
						onClick={() => void handleExport()}
					>
						<Download size={12} /> Xuất .jsonl
					</button>
					<button
						type="button"
						className="apple-ib"
						aria-label="Đổi giao diện sáng tối"
						onClick={onToggleTheme}
					>
						{resolvedTheme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
					</button>
				</header>

				<div className="workspace-body" style={{ background: "var(--win)" }}>
					<div className="log-table-wrap">
						<table className="log-table">
							<thead>
								<tr>
									<th scope="col" style={{ width: "14%" }}>
										Thời gian
									</th>
									<th scope="col" style={{ width: "6%" }}>
										Hướng
									</th>
									<th scope="col" style={{ width: "18%" }}>
										Loại
									</th>
									<th scope="col" style={{ width: "33%" }}>
										Nội dung
									</th>
									<th scope="col" className="num" style={{ width: "10%" }}>
										Cỡ
									</th>
									<th scope="col" className="num" style={{ width: "9%" }}>
										Độ trễ
									</th>
									<th scope="col" style={{ width: "10%" }}>
										Trạng thái
									</th>
								</tr>
							</thead>
							<tbody>
								{!filtered.length && (
									<tr>
										<td
											colSpan={7}
											style={{
												textAlign: "center",
												padding: "36px 16px",
												color: "var(--t2)",
											}}
										>
											{mergedEntries.length
												? "Không có sự kiện khớp bộ lọc."
												: "Chưa có request nào. Bắt đầu dịch để theo dõi luồng WebSocket trực tiếp."}
										</td>
									</tr>
								)}
								{filtered.map((entry) => {
									const isSelected = currentEntry?.id === entry.id;
									return (
										<tr
											key={entry.id}
											className="log-row"
											data-selected={isSelected}
											onClick={() => setSelectedEntryId(entry.id)}
										>
											<td className="mono">{formatClock(entry.timestampMs)}</td>
											<td className={`log-dir ${entry.direction}`}>
												{entry.direction === "up" ? "↑" : "↓"}
											</td>
											<td style={{ fontWeight: 600 }}>{entry.kind}</td>
											<td className="log-summary-cell" title={entry.summary}>
												{entry.summary}
											</td>
											<td className="mono num">{formatSize(entry.bytes)}</td>
											<td className="mono num">
												{entry.latencyMs != null
													? `${entry.latencyMs} ms`
													: "—"}
											</td>
											<td>
												<span className={`lvl-badge ${entry.level}`}>
													{LEVEL_LABEL[entry.level]}
												</span>
											</td>
										</tr>
									);
								})}
							</tbody>
						</table>
					</div>

					<aside className="apple-inspector wide" aria-label="Chi tiết sự kiện">
						{currentEntry ? (
							<>
								<div style={{ display: "flex", alignItems: "center", gap: 8 }}>
									<span style={{ fontSize: 15, fontWeight: 700 }}>
										{currentEntry.kind}
									</span>
									<span className={`lvl-badge ${currentEntry.level}`}>
										{LEVEL_LABEL[currentEntry.level]}
									</span>
								</div>
								<div className="apple-grp">
									<div className="apple-r compact">
										<span>Thời gian</span>
										<span className="mono">
											{formatClock(currentEntry.timestampMs)}
										</span>
									</div>
									<div className="apple-r compact">
										<span>Hướng</span>
										<span className="apple-r-value">
											{currentEntry.direction === "up"
												? "Gửi lên Gemini"
												: "Nhận từ Gemini"}
										</span>
									</div>
									<div className="apple-r compact">
										<span>Kích thước</span>
										<span className="mono">
											{formatSize(currentEntry.bytes)}
										</span>
									</div>
									<div className="apple-r compact">
										<span>Độ trễ</span>
										<span className="mono">
											{currentEntry.latencyMs != null
												? `${currentEntry.latencyMs} ms`
												: "—"}
										</span>
									</div>
								</div>
								<div
									style={{
										display: "flex",
										justifyContent: "space-between",
										alignItems: "center",
									}}
								>
									<span className="insp-section-title">Payload</span>
									<button
										type="button"
										className="apple-pop"
										style={{ height: 22, fontSize: 11.5 }}
										onClick={() => void handleCopyJson()}
									>
										<Copy size={11} /> Sao chép JSON
									</button>
								</div>
								<pre className="payload-pre">{currentEntry.payloadJson}</pre>
								<div className="apple-note">
									Dữ liệu audio và nội dung lời nói chỉ hiện kích thước, không
									lưu nội dung gốc. API key và session handle luôn bị ẩn.
								</div>
							</>
						) : (
							<div className="apple-note">
								Chọn một dòng sự kiện bên trái để xem chi tiết payload JSON đã
								ẩn dữ liệu nhạy cảm.
							</div>
						)}
					</aside>
				</div>

				<footer className="apple-footer">
					<span>
						Hiện {filtered.length} /{" "}
						{(
							activeSession?.totalEvents ?? mergedEntries.length
						).toLocaleString("vi-VN")}{" "}
						sự kiện
					</span>
					<span>↑ {formatSize(bytesUp)}</span>
					<span>↓ {formatSize(bytesDown)}</span>
					<span>
						Độ trễ TB{" "}
						{activeSession?.avgLatencyMs != null
							? `${activeSession.avgLatencyMs} ms`
							: "—"}
					</span>
					<span>{errorCount} lỗi</span>
					<span className="right">
						{logPaused ? "Đã tạm dừng" : "Đang cập nhật trực tiếp"}
					</span>
				</footer>
			</main>
		</div>
	);
}
