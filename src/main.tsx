import {
	QueryClient,
	QueryClientProvider,
	useQuery,
	useQueryClient,
} from "@tanstack/react-query";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Toaster, toast } from "sonner";
import {
	type CredentialSource,
	commands,
	events,
	type NoteRef,
	type SessionMode,
	type Settings_Serialize,
} from "./bindings";
import { CredentialDialog } from "./features/credentials/dialog";
import { RequestLogWorkspace } from "./features/logs/workspace";
import { NoteWorkspace } from "./features/notes/workspace";
import { useSession } from "./features/session/store";
import { DEFAULT_SETTINGS } from "./features/settings/catalog";
import {
	SettingsWorkspace,
	type ThemePreference,
} from "./features/settings/workspace";
import { CaptionOverlay } from "./features/subtitles/overlay";
import { empty, replay } from "./features/subtitles/transcript";
import { detail, errorText, value } from "./ipc";
import { isPrimaryMod } from "./lib/platform";
import "./style.css";

const THEME_STORAGE_KEY = "livehub.theme";

type AppView = "main" | "settings" | "logs";

function readInitialTheme(): ThemePreference {
	try {
		const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
		if (saved === "light" || saved === "dark" || saved === "system") {
			return saved;
		}
	} catch {
		// ignore storage errors
	}
	return "system";
}

function useTheme(preference: ThemePreference) {
	const [systemDark, setSystemDark] = useState(() =>
		typeof window !== "undefined" && window.matchMedia
			? window.matchMedia("(prefers-color-scheme: dark)").matches
			: false,
	);

	useEffect(() => {
		if (typeof window === "undefined" || !window.matchMedia) return;
		const mq = window.matchMedia("(prefers-color-scheme: dark)");
		const handler = (event: MediaQueryListEvent) =>
			setSystemDark(event.matches);
		mq.addEventListener("change", handler);
		return () => mq.removeEventListener("change", handler);
	}, []);

	const resolved: "light" | "dark" =
		preference === "system" ? (systemDark ? "dark" : "light") : preference;

	useEffect(() => {
		document.documentElement.dataset.theme = resolved;
	}, [resolved]);

	return resolved;
}

function useNativeEvents(
	onError: (error: import("./bindings").AppError) => void,
	onNote: (note: NoteRef) => void,
) {
	useEffect(() => {
		let disposed = false;
		const disposers: (() => void)[] = [];
		const { setStatus, setMetrics, caption, appendLog } = useSession.getState();
		function bind(handle: Promise<() => void>) {
			return handle.then((unlisten) => {
				if (disposed) unlisten();
				else disposers.push(unlisten);
			});
		}
		void Promise.all([
			bind(events.sessionStatus.listen(({ payload }) => setStatus(payload))),
			bind(events.audioMetrics.listen(({ payload }) => setMetrics(payload))),
			bind(events.caption.listen(({ payload }) => caption(payload))),
			bind(events.noteRef.listen(({ payload }) => onNote(payload))),
			bind(events.requestLogEntry.listen(({ payload }) => appendLog(payload))),
			bind(events.sessionError.listen(({ payload }) => onError(payload.error))),
		])
			.then(async () => {
				const status = await commands.getStatus();
				if (!disposed) setStatus(status);
			})
			.catch(() => {});
		return () => {
			disposed = true;
			for (const fn of disposers) fn();
		};
	}, [onError, onNote]);
}

function App() {
	const [legacyTheme] = useState<ThemePreference>(readInitialTheme);
	const themeMigration = useRef(false);
	const [view, setView] = useState<AppView>("main");
	const [mode, setMode] = useState<SessionMode>("translate");
	const [keyOpen, setKeyOpen] = useState(false);
	const [key, setKey] = useState<CredentialSource | null>(null);
	const [draft, setDraft] = useState<Settings_Serialize | null>(null);
	const [selected, setSelected] = useState<string | null>(null);
	const [pending, setPending] = useState(false);
	const [liveGain, setLiveGain] = useState<number>(0.85);
	const client = useQueryClient();
	const { status, metrics, note, source, output, errorBadgeCount } =
		useSession();

	const settingsOpen = view === "settings";

	const settings = useQuery({
		queryKey: ["settings"],
		queryFn: () => value(commands.getSettings()),
		retry: false,
	});
	const activeSettings = settings.data ?? DEFAULT_SETTINGS;
	const preference = activeSettings.theme ?? legacyTheme;
	const resolved = useTheme(preference);

	// Migrate the old WebView preference once; new changes live in settings.json.
	const setPreference = useCallback(
		async (theme: ThemePreference) => {
			if (!settings.data || pending) return;
			setPending(true);
			const next = { ...settings.data, theme };
			try {
				await value(commands.setSettings(next));
				client.setQueryData(["settings"], next);
				setDraft((old) => (old ? { ...old, theme } : old));
				try {
					window.localStorage.removeItem(THEME_STORAGE_KEY);
				} catch {
					/* legacy storage unavailable */
				}
			} catch (e) {
				toast.error(errorText(e));
			} finally {
				setPending(false);
			}
		},
		[client, pending, settings.data],
	);

	useEffect(() => {
		if (!settings.data || pending || themeMigration.current) return;
		themeMigration.current = true;
		if (settings.data.theme === null) void setPreference(legacyTheme);
	}, [legacyTheme, pending, setPreference, settings.data]);

	useEffect(() => {
		setLiveGain(activeSettings.gain ?? 0.85);
	}, [activeSettings.gain]);

	const permissions = useQuery({
		queryKey: ["permissions"],
		queryFn: () => commands.hasCapturePermission(),
		refetchOnWindowFocus: "always",
		retry: false,
	});
	const devices = useQuery({
		queryKey: ["devices"],
		queryFn: () => value(commands.listOutputDevices()),
		enabled: settingsOpen,
		retry: false,
	});
	const apps = useQuery({
		queryKey: ["apps"],
		queryFn: () => value(commands.listCapturableApps()),
		enabled: settingsOpen && permissions.data === true,
		retry: false,
	});
	const catalog = useQuery({
		queryKey: ["providers"],
		queryFn: () => commands.providerCatalog(),
		enabled: settingsOpen,
		retry: false,
	});
	const notes = useQuery({
		queryKey: ["notes"],
		queryFn: () => value(commands.listNotes()),
		retry: false,
		refetchOnWindowFocus: false,
	});
	const list = note
		? [note, ...(notes.data ?? []).filter((item) => item.id !== note.id)]
		: (notes.data ?? []);
	const current =
		list.find((item) => item.id === (selected ?? list[0]?.id)) ??
		list[0] ??
		null;
	const active = ["connecting", "live", "reconnecting", "stopping"].includes(
		status.phase,
	);
	const currentLive = active && !!note && current?.id === note.id;
	const read = useQuery({
		queryKey: ["note", current?.id],
		queryFn: () => value(commands.readNote(current?.id ?? "")),
		enabled: !!current && !currentLive,
		retry: false,
		gcTime: 0,
	});
	const archived = useMemo(
		() =>
			read.data
				? replay(read.data.captions)
				: { source: empty(), output: empty() },
		[read.data],
	);
	const onNote = useCallback(
		(newNote: NoteRef) => {
			useSession.getState().startNote(newNote);
			setSelected(newNote.id);
			client.setQueryData<NoteRef[]>(["notes"], (previous) => [
				newNote,
				...(previous ?? []).filter((item) => item.id !== newNote.id),
			]);
		},
		[client],
	);
	const onError = useCallback((error: import("./bindings").AppError) => {
		if (error.code === "missingKey") {
			setView("settings");
			setKey("missing");
			setKeyOpen(true);
			return;
		}
		if (error.code === "permission") {
			setView("settings");
		}
		toast.error(detail(error));
	}, []);
	useNativeEvents(onError, onNote);
	useEffect(() => {
		if (!active && note)
			void client.invalidateQueries({ queryKey: ["note", note.id] });
	}, [active, client, note]);

	const toggleSession = useCallback(async () => {
		if (pending || status.phase === "stopping") return;
		setPending(true);
		try {
			if (active) {
				await value(commands.stopSession());
				return;
			}
			if (permissions.data === false) {
				setView("settings");
				return;
			}
			await value(commands.startSession(mode));
		} catch (e) {
			toast.error(errorText(e));
		} finally {
			setPending(false);
		}
	}, [active, mode, pending, permissions.data, status.phase]);

	// Cross-platform keyboard shortcuts: ⌘/Ctrl+R start/stop, ⌘/Ctrl+, settings, ⌘/Ctrl+L logs, Escape back
	useEffect(() => {
		function onKeyDown(event: KeyboardEvent) {
			const target = event.target as HTMLElement | null;
			const inInput =
				target &&
				(target.tagName === "INPUT" ||
					target.tagName === "TEXTAREA" ||
					target.tagName === "SELECT");
			if (isPrimaryMod(event) && !event.shiftKey && !event.altKey) {
				const k = event.key.toLowerCase();
				if (k === "r") {
					event.preventDefault();
					void toggleSession();
				} else if (k === ",") {
					event.preventDefault();
					setView("settings");
				} else if (k === "l") {
					event.preventDefault();
					setView("logs");
				}
			} else if (
				event.key === "Escape" &&
				!keyOpen &&
				!inInput &&
				view !== "main"
			) {
				setView("main");
			}
		}
		window.addEventListener("keydown", onKeyDown);
		return () => window.removeEventListener("keydown", onKeyDown);
	}, [keyOpen, toggleSession, view]);

	async function save() {
		if (!draft) return;
		setPending(true);
		try {
			const next = { ...draft, theme: preference };
			await value(commands.setSettings(next));
			client.setQueryData(["settings"], next);
			setKey(null);
			setDraft(null);
			toast.success("Đã lưu cài đặt");
		} catch (e) {
			toast.error(errorText(e));
		} finally {
			setPending(false);
		}
	}

	async function toggleCaptions() {
		if (active || pending || !settings.data) return;
		setPending(true);
		try {
			const next: Settings_Serialize = {
				...settings.data,
				audioMode:
					settings.data.audioMode === "captionsOnly"
						? "original"
						: "captionsOnly",
			};
			await value(commands.setSettings(next));
			client.setQueryData(["settings"], next);
		} catch (e) {
			toast.error(errorText(e));
		} finally {
			setPending(false);
		}
	}

	async function deleteNote(id: string) {
		try {
			await value(commands.deleteNote(id));
			client.setQueryData<NoteRef[]>(["notes"], (previous) =>
				(previous ?? []).filter((item) => item.id !== id),
			);
			if (selected === id) {
				setSelected(null);
			}
			void client.invalidateQueries({ queryKey: ["notes"] });
			toast.success("Đã xóa note");
		} catch (e) {
			toast.error(errorText(e));
		}
	}

	function handleLiveGain(nextGain: number) {
		setLiveGain(nextGain);
		void value(commands.setSessionGain(nextGain)).catch((e) =>
			toast.error(errorText(e)),
		);
	}

	function handleReconnectNow() {
		void value(commands.reconnectSession()).catch((e) =>
			toast.error(errorText(e)),
		);
	}

	const toggleTheme = () =>
		setPreference(resolved === "dark" ? "light" : "dark");

	return (
		<>
			<Toaster theme={resolved} position="bottom-right" />
			{view === "settings" ? (
				<SettingsWorkspace
					value={draft ?? activeSettings}
					change={setDraft}
					providers={catalog.data ?? []}
					apps={apps.data ?? []}
					devices={devices.data ?? []}
					authorized={permissions.data}
					credential={key}
					disabled={active || pending}
					dirty={draft !== null}
					theme={preference}
					resolvedTheme={resolved}
					onTheme={setPreference}
					onToggleTheme={toggleTheme}
					onBack={() => setView("main")}
					onSave={() => void save()}
					onDiscard={() => setDraft(null)}
					onKey={() => setKeyOpen(true)}
					onPermission={() =>
						void value(commands.openCaptureSettings()).catch((e) =>
							toast.error(errorText(e)),
						)
					}
					refresh={() => {
						void permissions.refetch();
						void devices.refetch();
						if (permissions.data) void apps.refetch();
					}}
				/>
			) : view === "logs" ? (
				<RequestLogWorkspace
					status={status}
					credential={key}
					resolvedTheme={resolved}
					onToggleTheme={toggleTheme}
					onBack={() => setView("main")}
				/>
			) : (
				<NoteWorkspace
					list={list}
					selected={current}
					select={setSelected}
					onDelete={deleteNote}
					onReconnect={handleReconnectNow}
					onToggleSession={() => void toggleSession()}
					onModeChange={setMode}
					onToggleCaptions={() => void toggleCaptions()}
					canToggleCaptions={!!settings.data}
					onOpenSettings={() => setView("settings")}
					onOpenLogs={() => setView("logs")}
					onToggleTheme={toggleTheme}
					onLiveGain={handleLiveGain}
					resolvedTheme={resolved}
					mode={mode}
					pending={pending}
					active={currentLive}
					anyActive={active}
					liveNoteId={active && note ? note.id : null}
					status={status}
					metrics={metrics}
					liveGain={liveGain}
					errorBadgeCount={errorBadgeCount}
					currentSettings={activeSettings}
					source={currentLive ? source : archived.source}
					output={currentLive ? output : archived.output}
					loading={!currentLive && !!current && read.isPending}
					error={
						notes.error
							? errorText(notes.error)
							: !currentLive && read.error
								? errorText(read.error)
								: ""
					}
				/>
			)}
			<CredentialDialog
				endpoint={
					settings.data?.provider === "gateway"
						? settings.data.gatewayUrl
						: "Google Gemini"
				}
				open={keyOpen}
				close={() => setKeyOpen(false)}
				source={key}
				update={setKey}
			/>
		</>
	);
}

const root = document.getElementById("root");
if (root) {
	const isOverlay = isTauri() && getCurrentWebviewWindow().label === "captions";
	createRoot(root).render(
		isOverlay ? (
			<CaptionOverlay />
		) : (
			<QueryClientProvider client={new QueryClient()}>
				<App />
			</QueryClientProvider>
		),
	);
}
