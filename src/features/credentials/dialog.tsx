import { Check, Eye, EyeOff, KeyRound, LockKeyhole, X } from "lucide-react";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { type CredentialSource, commands } from "../../bindings";
import { Button } from "../../components/ui/button";
import { errorText, value } from "../../ipc";
import { LOCAL_STORE_NAME, LOCAL_STORE_SHORT } from "../../lib/platform";

export const keyLabel = {
	environment: "Biến môi trường",
	localFile: `Đã lưu trong ${LOCAL_STORE_SHORT}`,
	missing: "Chưa lưu API key",
};

export function CredentialDialog({
	endpoint,
	open,
	close,
	source,
	update,
}: {
	endpoint: string;
	open: boolean;
	close: () => void;
	source: CredentialSource | null;
	update: (source: CredentialSource) => void;
}) {
	const dialog = useRef<HTMLDialogElement>(null);
	const keyInput = useRef<HTMLInputElement>(null);
	const [pending, setPending] = useState(false);
	const [revealed, setRevealed] = useState(false);
	const [remove, setRemove] = useState(false);
	const [error, setError] = useState("");
	const [info, setInfo] = useState("");
	useEffect(() => {
		const node = dialog.current;
		if (open && node && !node.open) node.showModal();
		if (!open && node?.open) node.close();
	}, [open]);

	function clearAndClose() {
		if (keyInput.current) keyInput.current.value = "";
		setRevealed(false);
		setRemove(false);
		setError("");
		setInfo("");
		close();
	}

	async function operate(
		action: () => Promise<CredentialSource>,
		message: string,
	) {
		setPending(true);
		setError("");
		setInfo("");
		try {
			update(await action());
			setRemove(false);
			setInfo(message);
		} catch (e) {
			setError(errorText(e));
		} finally {
			setPending(false);
		}
	}

	function save(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const input = keyInput.current;
		if (!input) return;
		const key = input.value;
		if (!key.trim()) {
			setError("Nhập API key trước khi lưu.");
			return;
		}
		input.value = "";
		setRevealed(false);
		void operate(() => value(commands.saveCredential(key)), "Đã lưu API key.");
	}

	return (
		<dialog
			ref={dialog}
			className="key-dialog"
			aria-labelledby="key-title"
			onCancel={(event) => {
				event.preventDefault();
				if (!pending) clearAndClose();
			}}
		>
			<header className="key-head">
				<div className="key-icon">
					<KeyRound size={23} />
				</div>
				<Button
					className="close-key"
					aria-label="Đóng màn cấu hình"
					disabled={pending}
					onClick={clearAndClose}
				>
					<X size={18} />
				</Button>
			</header>

			<h2 id="key-title">API key</h2>
			<p className="key-description">
				Đích: {endpoint}. LiveHub lưu key trong {LOCAL_STORE_NAME} (không mã
				hóa). App không hiển thị lại key sau khi lưu.
			</p>
			<div className="key-source">
				<LockKeyhole size={16} />
				<span className="key-source-text">
					{source ? keyLabel[source] : "Chưa kiểm tra key"}
				</span>
				<Button
					disabled={pending}
					onClick={() =>
						void operate(
							() => value(commands.credentialStatus()),
							"Đã kiểm tra cục bộ.",
						)
					}
				>
					Kiểm tra
				</Button>
			</div>
			{source === "environment" ? (
				<p className="key-feedback">
					Bản này dùng key từ biến môi trường. Bỏ biến đó và mở lại app nếu muốn
					lưu vào {LOCAL_STORE_SHORT}.
				</p>
			) : (
				<form onSubmit={save}>
					<label htmlFor="gemini-key">API key</label>
					<div className="key-input">
						<input
							id="gemini-key"
							ref={keyInput}
							type={revealed ? "text" : "password"}
							placeholder="Dán API key vào đây"
							autoComplete="off"
							spellCheck={false}
							autoCapitalize="off"
							maxLength={516}
							disabled={pending}
						/>
						<Button
							aria-label={revealed ? "Ẩn key" : "Hiện key"}
							disabled={pending}
							onClick={() => setRevealed(!revealed)}
						>
							{revealed ? <EyeOff size={17} /> : <Eye size={17} />}
						</Button>
					</div>
					<div className="key-actions">
						{source === "localFile" && (
							<Button
								className="delete-key"
								disabled={pending}
								onClick={() => setRemove(true)}
							>
								Xóa key đã lưu
							</Button>
						)}
						<Button type="submit" variant="primary" disabled={pending}>
							<LockKeyhole size={15} />
							Lưu vào {LOCAL_STORE_SHORT}
						</Button>
					</div>
				</form>
			)}
			{remove && (
				<div className="key-remove">
					<span>Xóa key của bản LiveHub này khỏi {LOCAL_STORE_SHORT}?</span>
					<Button disabled={pending} onClick={() => setRemove(false)}>
						Hủy
					</Button>
					<Button
						className="delete-key"
						disabled={pending}
						onClick={() =>
							void operate(
								() => value(commands.removeCredential()),
								"Đã xóa key đã lưu.",
							)
						}
					>
						Xác nhận xóa
					</Button>
				</div>
			)}
			{error && (
				<p className="error key-feedback" role="alert">
					{error}
				</p>
			)}
			{info && (
				<p className="key-feedback" role="status">
					<Check size={15} />
					{info}
				</p>
			)}
		</dialog>
	);
}
