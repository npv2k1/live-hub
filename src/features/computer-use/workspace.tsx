import { ArrowLeft, Camera, Monitor, ShieldCheck, Square } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type CaptureView, commands, type ProposalView } from "../../bindings";
import { errorText, value } from "../../ipc";
import "./workspace.css";

type Action =
	| { kind: "click"; x: number; y: number }
	| { kind: "scroll"; x: number; y: number; lines: number }
	| { kind: "replace_text"; text: string }
	| { kind: "done" };

function actionOf(proposal: ProposalView | null): Action | null {
	return proposal ? (JSON.parse(proposal.action) as Action) : null;
}

function actionLabel(action: Action) {
	switch (action.kind) {
		case "click":
			return "Bấm vị trí được đánh dấu";
		case "scroll":
			return `Cuộn ${action.lines > 0 ? "lên" : "xuống"} ${Math.abs(action.lines)} dòng`;
		case "replace_text":
			return "Thay toàn bộ nội dung ô đang được focus";
		case "done":
			return "Model báo đã hoàn tất";
	}
}

export function ComputerUseWorkspace({ onBack }: { onBack: () => void }) {
	const [permissions, setPermissions] =
		useState<Awaited<ReturnType<typeof commands.computerPermissions>>>();
	const [endpoint, setEndpoint] = useState("http://127.0.0.1:11434/v1");
	const [model, setModel] = useState("qwen3-vl:2b");
	const [goal, setGoal] = useState("");
	const [secret, setSecret] = useState("");
	const [capture, setCapture] = useState<CaptureView | null>(null);
	const [proposal, setProposal] = useState<ProposalView | null>(null);
	const [busy, setBusy] = useState(false);
	const [message, setMessage] = useState("");
	const operation = useRef(0);
	const action = actionOf(proposal);
	const marker =
		action?.kind === "click" || action?.kind === "scroll" ? action : null;

	useEffect(() => {
		let mounted = true;
		const refresh = () => {
			void commands
				.computerPermissions()
				.then((result) => {
					if (mounted) setPermissions(result);
				})
				.catch((err) => {
					if (mounted) setMessage(errorText(err));
				});
		};
		refresh();
		window.addEventListener("focus", refresh);
		return () => {
			mounted = false;
			operation.current += 1;
			window.removeEventListener("focus", refresh);
			void commands.computerStop().catch(() => {});
		};
	}, []);

	async function run<T>(promise: () => Promise<T>, apply: (data: T) => void) {
		const id = ++operation.current;
		setBusy(true);
		setMessage("");
		try {
			const result = await promise();
			if (id === operation.current) apply(result);
		} catch (error) {
			if (id === operation.current) setMessage(errorText(error));
		} finally {
			if (id === operation.current) setBusy(false);
		}
	}

	function stop() {
		operation.current += 1;
		setCapture(null);
		setProposal(null);
		setMessage("Đã hủy kế hoạch và xóa ảnh khỏi phiên.");
		void commands
			.computerStop()
			.then(() => setBusy(false))
			.catch((err) => {
				setBusy(false);
				setMessage(errorText(err));
			});
	}

	function captureScreen() {
		setProposal(null);
		setCapture(null);
		void run(() => value(commands.computerCapture()), setCapture);
	}

	function plan() {
		if (!capture) return;
		setProposal(null);
		void run(
			() =>
				value(
					commands.computerPlan(
						capture.id,
						endpoint.trim(),
						model.trim(),
						goal.trim(),
					),
				),
			setProposal,
		);
	}

	function approve() {
		if (!proposal) return;
		const id = proposal.id;
		setProposal(null);
		setCapture(null);
		void run(() => value(commands.computerApprove(id)), setMessage);
	}

	function saveKey() {
		if (!secret) return;
		const key = secret;
		setSecret("");
		void run(
			() => value(commands.computerSaveKey(endpoint.trim(), key)),
			() => setMessage("Đã lưu key riêng cho endpoint trong Keychain."),
		);
	}

	const enabled =
		permissions?.supported && permissions.screen && permissions.accessibility;
	return (
		<section className="computer-workspace">
			<header className="computer-header">
				<button
					type="button"
					className="apple-ib"
					aria-label="Quay lại Live Translate"
					onClick={() => {
						stop();
						onBack();
					}}
				>
					<ArrowLeft size={18} />
				</button>
				<div className="computer-heading">
					<Monitor size={20} /> Computer Use
				</div>
				<button type="button" className="computer-secondary" onClick={stop}>
					<Square size={14} /> Dừng
				</button>
			</header>
			<div className="computer-grid">
				<aside className="computer-panel">
					<h2>Tác vụ</h2>
					<label htmlFor="computer-goal">Bạn muốn làm gì?</label>
					<textarea
						id="computer-goal"
						rows={4}
						value={goal}
						maxLength={4000}
						disabled={busy}
						onChange={(e) => {
							setGoal(e.target.value);
							setProposal(null);
						}}
						placeholder="Ví dụ: Mở trang tìm kiếm và nhập từ khóa…"
					/>
					<div className="computer-permissions">
						<ShieldCheck size={16} />
						<span>
							{permissions?.supported === false
								? "Pilot chỉ hỗ trợ macOS 14+"
								: enabled
									? "Đã cấp quyền"
									: "Cần Screen Recording và Accessibility"}
						</span>
					</div>
					{permissions?.supported !== false && !enabled && (
						<button
							type="button"
							className="computer-secondary"
							disabled={busy || !permissions}
							onClick={() =>
								void run(
									() => value(commands.computerRequestPermissions()),
									() =>
										setMessage("Cấp quyền trong System Settings rồi quay lại."),
								)
							}
						>
							Mở cài đặt quyền
						</button>
					)}
					<details className="computer-provider" open>
						<summary>Provider / Model</summary>
						<label htmlFor="computer-endpoint">
							OpenAI-compatible base URL
						</label>
						<input
							id="computer-endpoint"
							value={endpoint}
							onChange={(e) => {
								setEndpoint(e.target.value);
								setProposal(null);
							}}
							disabled={busy}
						/>
						<label htmlFor="computer-model">Vision model</label>
						<input
							id="computer-model"
							value={model}
							onChange={(e) => {
								setModel(e.target.value);
								setProposal(null);
							}}
							disabled={busy}
						/>
						<label htmlFor="computer-api-key">API key (tùy chọn)</label>
						<input
							id="computer-api-key"
							type="password"
							value={secret}
							autoComplete="off"
							onChange={(e) => setSecret(e.target.value)}
							disabled={busy}
						/>
						<button
							type="button"
							className="computer-secondary"
							disabled={busy || !secret || !endpoint.trim()}
							onClick={saveKey}
						>
							Lưu key
						</button>
					</details>
					<button
						type="button"
						className="computer-primary"
						disabled={!enabled || busy}
						onClick={captureScreen}
					>
						<Camera size={16} /> Chụp màn hình chính
					</button>
					<button
						type="button"
						className="computer-primary"
						disabled={
							!capture ||
							!goal.trim() ||
							!model.trim() ||
							!endpoint.trim() ||
							busy
						}
						onClick={plan}
					>
						Gửi ảnh & lập kế hoạch
					</button>
					<p className="computer-hint">
						Ảnh và yêu cầu chỉ được gửi đến endpoint hiển thị khi bạn bấm lập kế
						hoạch. Mỗi bước cần phê duyệt.
					</p>
				</aside>
				<main className="computer-panel computer-preview">
					<div className="computer-preview-title">
						<h2>Quan sát màn hình</h2>
						<span>
							{busy
								? "Đang xử lý…"
								: capture
									? "Ảnh trong phiên"
									: "Chưa có ảnh"}
						</span>
					</div>
					{capture ? (
						<div className="computer-image">
							<img src={capture.image} alt="Ảnh màn hình chính chờ xem xét" />
							{action?.kind === "replace_text" && capture.field && (
								<span
									className="computer-field"
									style={{
										left: `${capture.field[0]}%`,
										top: `${capture.field[1]}%`,
										width: `${capture.field[2]}%`,
										height: `${capture.field[3]}%`,
									}}
									aria-hidden="true"
								/>
							)}
							{marker && (
								<span
									className="computer-target"
									style={{
										left: `${marker.x / 10}%`,
										top: `${marker.y / 10}%`,
									}}
									aria-hidden="true"
								/>
							)}
						</div>
					) : (
						<div className="computer-empty">
							<Monitor size={42} />
							<p>Chụp màn hình để bắt đầu.</p>
						</div>
					)}
					{proposal && action && (
						<div className="computer-proposal">
							<h2>{actionLabel(action)}</h2>
							<p>{proposal.summary}</p>
							{action.kind === "replace_text" && <pre>{action.text}</pre>}
							{marker && (
								<p>
									Tọa độ tương đối: {marker.x}, {marker.y} / 999
								</p>
							)}
							<div className="computer-actions">
								<button
									type="button"
									className="computer-secondary"
									onClick={stop}
								>
									Hủy
								</button>
								<button
									type="button"
									className="computer-primary"
									disabled={busy}
									onClick={approve}
								>
									{action.kind === "done"
										? "Ghi nhận"
										: "Phê duyệt đúng thao tác này"}
								</button>
							</div>
						</div>
					)}
					{message && (
						<p role="status" className="computer-message">
							{message}
						</p>
					)}
				</main>
			</div>
		</section>
	);
}
