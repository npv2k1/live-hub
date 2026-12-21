use super::{AudioFuture, AudioSource};
use crate::{
    config::{AudioMode, Choice, Settings},
    error::AppError,
};
use std::{
    collections::{HashSet, VecDeque},
    ffi::c_void,
    mem::{size_of, ManuallyDrop},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::sync::Notify;
use windows::{
    core::{implement, Interface, Ref, HRESULT, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, RPC_E_CHANGED_MODE, S_FALSE, S_OK, WAIT_OBJECT_0},
        Media::Audio::{
            eConsole, eRender, ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
            IActivateAudioInterfaceCompletionHandler,
            IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
            IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
            AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
            AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
            PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX, WAVE_FORMAT_PCM,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, StructuredStorage::PROPVARIANT,
                BLOB, CLSCTX_ALL, COINIT_MULTITHREADED,
            },
            Threading::{
                CreateEventW, OpenProcess, QueryFullProcessImageNameW, SetEvent,
                WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
            Variant::VT_BLOB,
        },
    },
};

const CAPTURE_RATE: usize = 48_000;
const CHANNELS: usize = 2;
const QUEUE_CAPACITY: usize = 12_000;
const ACTIVATION_TIMEOUT_MS: u32 = 5_000;
const PACKET_WAIT_MS: u32 = 100;
const BUFFER_DURATION_100NS: i64 = 200_000; // 20 ms

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> Result<Self, AppError> {
        // SAFETY: Initializes COM on the current thread with balanced Drop.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(AppError::Capture(format!(
                "Không thể khởi tạo COM ({hr:?})"
            )))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Balances a matching CoInitializeEx(S_OK/S_FALSE) on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

struct EventHandle(HANDLE);

impl EventHandle {
    fn create() -> Result<Self, AppError> {
        // SAFETY: Creates an unnamed auto-reset Win32 event owned by this wrapper.
        unsafe { CreateEventW(None, false, false, None) }
            .map(Self)
            .map_err(|e| AppError::Capture(format!("Không tạo được event WASAPI: {e}")))
    }

    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for EventHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Closes the owned Win32 event handle once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivationHandler {
    event: isize,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        _activateoperation: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let handle = HANDLE(self.event as *mut c_void);
        // SAFETY: Event handle stays valid until the caller waits and drops it.
        unsafe { SetEvent(handle) }
    }
}

struct SharedState {
    samples: Mutex<VecDeque<f32>>,
    ready: Notify,
    stop: AtomicBool,
    closed: AtomicBool,
    error: Mutex<Option<String>>,
}

struct WindowsCapture {
    shared: Arc<SharedState>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

pub fn authorized() -> bool {
    // Windows WASAPI loopback does not require a macOS-style Screen Recording prompt.
    true
}

pub fn open_preferences() -> Result<(), AppError> {
    std::process::Command::new("cmd")
        .args(["/C", "start", "", "ms-settings:sound"])
        .spawn()
        .map(|_| ())
        .map_err(|_| AppError::Permission)
}

pub async fn list() -> Result<Vec<Choice>, AppError> {
    tokio::task::spawn_blocking(list_sessions)
        .await
        .map_err(|_| AppError::Capture("Không liệt kê được ứng dụng đang phát âm thanh".into()))?
}

fn list_sessions() -> Result<Vec<Choice>, AppError> {
    let _com = ComGuard::init_mta()?;
    let own_pid = std::process::id();
    // SAFETY: All COM calls are performed on an initialized MTA thread with checked errors.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| AppError::Capture(format!("IMMDeviceEnumerator lỗi: {e}")))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| AppError::Capture(format!("Không tìm thấy thiết bị phát: {e}")))?;
        let manager: IAudioSessionManager2 = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| AppError::Capture(format!("IAudioSessionManager2 lỗi: {e}")))?;
        let sessions = manager
            .GetSessionEnumerator()
            .map_err(|e| AppError::Capture(format!("GetSessionEnumerator lỗi: {e}")))?;
        let count = sessions
            .GetCount()
            .map_err(|e| AppError::Capture(format!("GetCount lỗi: {e}")))?;

        let mut seen = HashSet::new();
        let mut choices = Vec::new();
        for index in 0..count {
            let Ok(control) = sessions.GetSession(index) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = control2.GetProcessId() else {
                continue;
            };
            if pid == 0 || pid == own_pid || !seen.insert(pid) {
                continue;
            }
            let name = process_name(pid).unwrap_or_else(|| format!("App {pid}"));
            choices.push(Choice {
                id: pid.to_string(),
                label: format!("{name} (PID {pid})"),
            });
        }
        choices.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
        Ok(choices)
    }
}

fn process_name(pid: u32) -> Option<String> {
    // SAFETY: Opens the process solely to query its executable path and closes the handle.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let queried = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        queried.ok()?;
        let full = String::from_utf16_lossy(&buffer[..len as usize]);
        Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_owned)
    }
}

pub async fn open(settings: &Settings) -> Result<Box<dyn AudioSource>, AppError> {
    if !matches!(settings.audio_mode, AudioMode::Original) {
        return Err(AppError::Capture(
            "Chế độ nền 15% và chỉ tiếng dịch hiện chỉ hỗ trợ trên macOS 14.2+. Trên Windows, hãy chọn Gốc + dịch.".into(),
        ));
    }
    let own_pid = std::process::id();
    let target_pid = match settings.source_app.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let pid = raw.trim().parse::<u32>().map_err(|_| {
                AppError::Capture("Mã ứng dụng nguồn không hợp lệ trên Windows".into())
            })?;
            if pid == own_pid {
                return Err(AppError::Capture(
                    "Không thể chọn LiveHub làm nguồn âm thanh".into(),
                ));
            }
            Some(pid)
        }
        _ => None,
    };

    let shared = Arc::new(SharedState {
        samples: Mutex::new(VecDeque::with_capacity(QUEUE_CAPACITY)),
        ready: Notify::new(),
        stop: AtomicBool::new(false),
        closed: AtomicBool::new(false),
        error: Mutex::new(None),
    });
    let worker_shared = Arc::clone(&shared);
    let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), AppError>>(1);
    let worker = thread::Builder::new()
        .name("livehub-wasapi".into())
        .spawn(move || capture_thread(target_pid, own_pid, worker_shared, init_tx))
        .map_err(|e| AppError::Capture(format!("Không tạo được luồng thu âm: {e}")))?;

    let init = tokio::task::spawn_blocking(move || {
        init_rx
            .recv_timeout(Duration::from_secs(8))
            .map_err(|_| AppError::Capture("Quá thời gian khởi tạo WASAPI loopback".into()))?
    })
    .await
    .map_err(|_| AppError::Capture("Lỗi luồng khởi tạo WASAPI".into()))?;

    if let Err(err) = init {
        shared.stop.store(true, Ordering::Relaxed);
        let _ = tokio::task::spawn_blocking(move || worker.join()).await;
        return Err(err);
    }

    Ok(Box::new(WindowsCapture {
        shared,
        worker: Mutex::new(Some(worker)),
    }))
}

fn capture_thread(
    target_pid: Option<u32>,
    own_pid: u32,
    shared: Arc<SharedState>,
    init_tx: mpsc::SyncSender<Result<(), AppError>>,
) {
    let setup = init_wasapi(target_pid, own_pid);
    let (client, capture_client, sample_event, _com) = match setup {
        Ok(resources) => resources,
        Err(err) => {
            let _ = init_tx.send(Err(err));
            shared.closed.store(true, Ordering::Release);
            shared.ready.notify_one();
            return;
        }
    };

    // SAFETY: client was initialized successfully with EVENTCALLBACK and sample_event.
    if let Err(err) = unsafe { client.Start() } {
        let _ = init_tx.send(Err(AppError::Capture(format!(
            "Không bắt đầu được WASAPI capture: {err}"
        ))));
        shared.closed.store(true, Ordering::Release);
        shared.ready.notify_one();
        return;
    }

    let _ = init_tx.send(Ok(()));

    let mut run_error = None;
    while !shared.stop.load(Ordering::Relaxed) {
        // SAFETY: Waits briefly on the owned sample event handle.
        let wait = unsafe { WaitForSingleObject(sample_event.raw(), PACKET_WAIT_MS) };
        if wait != WAIT_OBJECT_0 {
            continue;
        }
        if let Err(err) = drain_packets(&capture_client, &shared) {
            run_error = Some(err);
            break;
        }
    }

    // SAFETY: Stops the started IAudioClient before releasing COM objects.
    let _ = unsafe { client.Stop() };
    drop(sample_event);
    drop(capture_client);
    drop(client);
    if let Some(err) = run_error {
        if let Ok(mut slot) = shared.error.lock() {
            *slot = Some(err);
        }
    }
    shared.closed.store(true, Ordering::Release);
    shared.ready.notify_one();
}

fn init_wasapi(
    target_pid: Option<u32>,
    own_pid: u32,
) -> Result<(IAudioClient, IAudioCaptureClient, EventHandle, ComGuard), AppError> {
    let com = ComGuard::init_mta()?;
    let (mode, pid) = match target_pid {
        Some(target) => (PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, target),
        None => (PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE, own_pid),
    };
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: mode,
            },
        },
    };

    // ManuallyDrop is mandatory: `params` lives on the stack, so PropVariantClear
    // must NOT attempt to CoTaskMemFree the blob pointer when this function returns.
    let mut prop = ManuallyDrop::new(PROPVARIANT::default());
    // SAFETY: Writes a VT_BLOB view over the live stack-allocated `params` struct.
    unsafe {
        let inner = &mut (*prop.Anonymous.Anonymous);
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast::<u8>(),
        };
    }

    let activated = EventHandle::create()?;
    let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler {
        event: activated.raw().0 as isize,
    }
    .into();

    // SAFETY: `params` and `prop` remain valid through ActivateAudioInterfaceAsync
    // and completion wait; `handler` is agile (#[implement] objects answer
    // IAgileObject by default), as WASAPI requires.
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*prop),
            &handler,
        )
    }
    .map_err(|e| {
        AppError::Capture(format!(
            "WASAPI Process Loopback không khả dụng (cần Windows 10 20348+ / Windows 11): {e}"
        ))
    })?;

    // SAFETY: Waits for ActivateCompleted callback with a bounded timeout.
    let waited = unsafe { WaitForSingleObject(activated.raw(), ACTIVATION_TIMEOUT_MS) };
    if waited != WAIT_OBJECT_0 {
        return Err(AppError::Capture(
            "Quá thời gian kích hoạt WASAPI Process Loopback".into(),
        ));
    }

    let mut hr = HRESULT(0);
    let mut unknown = None;
    // SAFETY: Operation is signaled complete; retrieves activation result.
    unsafe { operation.GetActivateResult(&mut hr, &mut unknown) }
        .map_err(|e| AppError::Capture(format!("GetActivateResult lỗi: {e}")))?;
    hr.ok().map_err(|e| {
        AppError::Capture(format!("Kích hoạt WASAPI Process Loopback thất bại: {e}"))
    })?;

    let client: IAudioClient = unknown
        .ok_or_else(|| AppError::Capture("WASAPI trả về IAudioClient rỗng".into()))?
        .cast()
        .map_err(|e| AppError::Capture(format!("Không chuyển được sang IAudioClient: {e}")))?;

    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: CAPTURE_RATE as u32,
        nAvgBytesPerSec: (CAPTURE_RATE * CHANNELS * size_of::<i16>()) as u32,
        nBlockAlign: (CHANNELS * size_of::<i16>()) as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };

    // SAFETY: Virtual process loopback requires an explicit WAVEFORMATEX (GetMixFormat returns E_NOTIMPL).
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            BUFFER_DURATION_100NS,
            0,
            &format,
            None,
        )
    }
    .map_err(|e| AppError::Capture(format!("IAudioClient::Initialize lỗi: {e}")))?;

    let sample_event = EventHandle::create()?;
    // SAFETY: sample_event outlives client because it is returned alongside it.
    unsafe { client.SetEventHandle(sample_event.raw()) }
        .map_err(|e| AppError::Capture(format!("SetEventHandle lỗi: {e}")))?;
    // SAFETY: Retrieves capture client interface from initialized audio client.
    let capture_client: IAudioCaptureClient = unsafe { client.GetService() }
        .map_err(|e| AppError::Capture(format!("GetService(IAudioCaptureClient) lỗi: {e}")))?;

    Ok((client, capture_client, sample_event, com))
}

fn drain_packets(capture: &IAudioCaptureClient, shared: &SharedState) -> Result<(), String> {
    loop {
        // SAFETY: Queries next packet size on the active capture client.
        let packet_frames = unsafe { capture.GetNextPacketSize() }
            .map_err(|e| format!("GetNextPacketSize lỗi: {e}"))?;
        if packet_frames == 0 {
            return Ok(());
        }
        let mut data = std::ptr::null_mut();
        let mut frames = 0u32;
        let mut flags = 0u32;
        // SAFETY: Obtains buffer pointer valid until matching ReleaseBuffer call.
        unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
            .map_err(|e| format!("GetBuffer lỗi: {e}"))?;

        let frame_count = frames as usize;
        if frame_count > 0 {
            if let Ok(mut queue) = shared.samples.lock() {
                let keep = frame_count.min(QUEUE_CAPACITY);
                let skip = frame_count - keep;
                let discard = (queue.len() + keep).saturating_sub(QUEUE_CAPACITY);
                queue.drain(..discard);
                if (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data.is_null() {
                    queue.extend(std::iter::repeat_n(0.0f32, keep));
                } else {
                    // SAFETY: Buffer contains `frame_count * CHANNELS` signed 16-bit PCM samples.
                    let pcm = unsafe {
                        std::slice::from_raw_parts(data.cast::<i16>(), frame_count * CHANNELS)
                    };
                    for pair in pcm[skip * CHANNELS..].chunks_exact(CHANNELS) {
                        let mono = ((f32::from(pair[0]) + f32::from(pair[1])) * 0.5) / 32_768.0;
                        queue.push_back(mono);
                    }
                }
                drop(queue);
                shared.ready.notify_one();
            }
        }

        // SAFETY: Balances the successful GetBuffer call above.
        unsafe { capture.ReleaseBuffer(frames) }.map_err(|e| format!("ReleaseBuffer lỗi: {e}"))?;
    }
}

impl AudioSource for WindowsCapture {
    fn sample_rate(&self) -> usize {
        CAPTURE_RATE
    }

    fn next(&self) -> AudioFuture<'_, Vec<f32>> {
        Box::pin(async {
            loop {
                let notified = self.shared.ready.notified();
                {
                    let mut queue = self
                        .shared
                        .samples
                        .lock()
                        .map_err(|_| AppError::Capture("Bộ đệm thu âm bị khóa".into()))?;
                    if !queue.is_empty() {
                        return Ok(queue.drain(..).collect());
                    }
                }
                if self.shared.closed.load(Ordering::Acquire) {
                    let msg = self
                        .shared
                        .error
                        .lock()
                        .ok()
                        .and_then(|mut slot| slot.take())
                        .unwrap_or_else(|| "Luồng âm thanh đã đóng".into());
                    return Err(AppError::Capture(msg));
                }
                notified.await;
            }
        })
    }

    fn clear_buffer(&self) {
        if let Ok(mut queue) = self.shared.samples.lock() {
            queue.clear();
        }
    }

    fn stop(&self) -> AudioFuture<'_, ()> {
        Box::pin(async {
            self.shared.stop.store(true, Ordering::Release);
            self.shared.ready.notify_one();
            let handle = self.worker.lock().ok().and_then(|mut slot| slot.take());
            if let Some(worker) = handle {
                let _ = tokio::task::spawn_blocking(move || worker.join()).await;
            }
            Ok(())
        })
    }
}
