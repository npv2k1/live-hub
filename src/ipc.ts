import type { AppError } from "./bindings";

const notes: Record<AppError["code"], string> = {
	unsupported: "Chưa hỗ trợ hệ điều hành này",
	permission: "Chưa cấp quyền thu âm hệ thống",
	missingKey: "Chưa cấu hình API key",
	credentialStore:
		"Không đọc hoặc lưu được file credentials.json. Kiểm tra quyền thư mục ~/.live-hub.",
	busy: "Đã có phiên dịch đang chạy",
	settings: "Cài đặt không hợp lệ",
	capture: "Không thu được audio",
	playback: "Không phát được audio",
	remote: "Không kết nối được Gemini",
	recording: "Không thể lưu hoặc mở bản ghi âm",
	notes: "Không đọc hoặc lưu được note trên máy",
	stopTimeout: "Đã hủy phiên khi quá thời gian dừng",
};
export function detail(error: AppError): string {
	return "detail" in error ? String(error.detail) : notes[error.code];
}
export async function value<T>(
	promise: Promise<
		{ status: "ok"; data: T } | { status: "error"; error: AppError }
	>,
): Promise<T> {
	const response = await promise;
	if (response.status === "error") throw new Error(detail(response.error));
	return response.data;
}
export function errorText(e: unknown) {
	return e instanceof Error ? e.message : "Không thể hoàn thành thao tác.";
}
