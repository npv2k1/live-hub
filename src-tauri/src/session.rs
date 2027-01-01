use crate::{
    audio::{self, AudioSource},
    config::{self, Settings},
    error::AppError,
    events::{AudioMetrics, Phase, SessionError, SessionStatus},
    live::{
        format_close_reason, normalize_model_id, sanitized_setup_payload, AttemptError, Event,
        Incoming, Live,
    },
    notes::{self, SessionMode},
    playback::Player,
    recording::{Feed, Recording},
    request_log::{LogDirection, LogLevel, NewLogEntry, RequestLogs},
};
use live_hub_core::{
    dsp::{encode, rms_db, Rate},
    queue::enqueue,
};
use serde_json::json;
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::AppHandle;
use tauri_specta::Event as _;
use tokio::{
    sync::{mpsc, Mutex as AsyncMutex, Notify},
    task::JoinHandle,
    time::{interval, sleep, timeout, MissedTickBehavior},
};
use tokio_tungstenite::tungstenite::Bytes;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct Sessions {
    running: AsyncMutex<Option<Running>>,
    status: Arc<Mutex<SessionStatus>>,
}

struct Running {
    stop: CancellationToken,
    task: JoinHandle<()>,
    live_gain: Arc<Mutex<Option<Arc<AtomicU32>>>>,
    reconnect_now: Arc<Notify>,
}

struct Context {
    app: AppHandle,
    status: Arc<Mutex<SessionStatus>>,
    stop: CancellationToken,
    reconnect_now: Arc<Notify>,
    live_gain: Arc<Mutex<Option<Arc<AtomicU32>>>>,
    logs: Arc<RequestLogs>,
}

impl Context {
    fn change(
        &self,
        phase: Phase,
        latency_ms: Option<u32>,
        reconnect_attempt: Option<u32>,
        detail: Option<String>,
    ) {
        let status = SessionStatus {
            phase,
            latency_ms,
            reconnect_attempt,
            detail,
        };
        if let Ok(mut saved) = self.status.lock() {
            *saved = status.clone();
        }
        crate::overlay::status(&self.app, phase);
        if status.emit(&self.app).is_err() {
            tracing::debug!("Could not emit status");
        }
    }

    fn failure(&self, error: AppError) {
        self.change(Phase::Failed, None, None, Some(error.to_string()));
        if (SessionError { error }).emit(&self.app).is_err() {
            tracing::debug!("Could not emit error");
        }
    }

    fn log(&self, entry: NewLogEntry) {
        self.logs.push(&self.app, entry);
    }

    fn emit_metrics(&self, input_db: f32, output_db: f32, buffered_ms: u32, underruns: u32) {
        if (AudioMetrics {
            input_db,
            output_db,
            buffered_ms,
            underruns,
        })
        .emit(&self.app)
        .is_err()
        {
            tracing::debug!("Could not emit audio metrics");
        }
    }
}

impl Sessions {
    pub fn status(&self) -> SessionStatus {
        self.status.lock().map(|v| v.clone()).unwrap_or_default()
    }

    pub async fn set_gain(&self, gain: f32) -> Result<(), AppError> {
        if !gain.is_finite() || !(0.0..=1.0).contains(&gain) {
            return Err(AppError::Settings("Âm lượng phải từ 0 đến 100%".into()));
        }
        let slot = self.running.lock().await;
        if let Some(job) = slot.as_ref() {
            if let Ok(guard) = job.live_gain.lock() {
                if let Some(handle) = guard.as_ref() {
                    handle.store(gain.to_bits(), Ordering::Relaxed);
                }
            }
        }
        Ok(())
    }

    pub async fn reconnect_now(&self) -> Result<(), AppError> {
        let slot = self.running.lock().await;
        if let Some(job) = slot.as_ref() {
            job.reconnect_now.notify_one();
        }
        Ok(())
    }

    pub async fn start(
        &self,
        app: AppHandle,
        logs: Arc<RequestLogs>,
        mode: SessionMode,
    ) -> Result<(), AppError> {
        if !cfg!(any(target_os = "macos", target_os = "windows")) {
            return Err(AppError::Unsupported);
        }
        if !audio::authorized() {
            return Err(AppError::Permission);
        }
        let mut slot = self.running.lock().await;
        if slot.as_ref().is_some_and(|job| !job.task.is_finished()) {
            return Err(AppError::Busy);
        }
        let mut settings = config::load(&app)?;
        settings.validate()?;
        if mode != SessionMode::Record && settings.captions_only() {
            settings.output_transcription = true;
            crate::overlay::show(&app).await?;
        }
        let live_gain = Arc::new(Mutex::new(None));
        let reconnect_now = Arc::new(Notify::new());
        let ctx = Context {
            app,
            status: Arc::clone(&self.status),
            stop: CancellationToken::new(),
            reconnect_now: Arc::clone(&reconnect_now),
            live_gain: Arc::clone(&live_gain),
            logs,
        };
        ctx.change(Phase::Connecting, None, None, None);
        let stop = ctx.stop.clone();
        let task = tokio::spawn(async move {
            let result = run(&ctx, settings, mode).await;
            if let Ok(mut guard) = ctx.live_gain.lock() {
                *guard = None;
            }
            crate::overlay::hide(&ctx.app);
            match result {
                Err(e) if !ctx.stop.is_cancelled() || matches!(e, AppError::Recording) => {
                    ctx.failure(e)
                }
                _ => ctx.change(Phase::Idle, None, None, None),
            }
        });
        *slot = Some(Running {
            stop,
            task,
            live_gain,
            reconnect_now,
        });
        Ok(())
    }

    pub async fn stop(&self, app: AppHandle) -> Result<(), AppError> {
        let mut slot = self.running.lock().await;
        let Some(mut job) = slot.take() else {
            return Ok(());
        };
        let ctx = Context {
            app,
            status: Arc::clone(&self.status),
            stop: job.stop,
            reconnect_now: job.reconnect_now,
            live_gain: job.live_gain,
            logs: Arc::new(RequestLogs::default()),
        };
        if !job.task.is_finished() {
            ctx.change(Phase::Stopping, None, None, None);
        }
        crate::overlay::hide(&ctx.app);
        ctx.stop.cancel();
        if timeout(Duration::from_millis(850), &mut job.task)
            .await
            .is_err()
        {
            job.task.abort();
            ctx.failure(AppError::StopTimeout);
            return Err(AppError::StopTimeout);
        }
        ctx.change(Phase::Idle, None, None, None);
        Ok(())
    }
}

async fn run(ctx: &Context, mut settings: Settings, mode: SessionMode) -> Result<(), AppError> {
    let translation = if mode == SessionMode::Record {
        // Local-only recording must not mute the source or access credentials.
        settings.audio_mode = config::AudioMode::Original;
        None
    } else {
        let bundle_id = settings.credential_id(&ctx.app);
        let root = crate::storage::root(&ctx.app)?;
        let Some(key) = ctx
            .stop
            .run_until_cancelled(tokio::task::spawn_blocking(move || {
                crate::credentials::key(&root, &bundle_id)
            }))
            .await
        else {
            return Ok(());
        };
        let key = zeroize::Zeroizing::new(key.map_err(|_| AppError::MissingKey)??);
        let player = crate::output_policy::open_player(settings.captions_only(), || {
            Player::open(
                settings.output_device.as_deref(),
                settings.gain,
                settings.playback_delay_ms,
                settings.jitter_buffer_ms,
            )
        })?;
        if let (Some(player), Ok(mut guard)) = (&player, ctx.live_gain.lock()) {
            *guard = Some(player.gain_handle());
        }
        Some((key, player))
    };
    let capture_settings = settings.capture_settings();
    let Some(capture) = ctx
        .stop
        .run_until_cancelled(audio::open(&capture_settings))
        .await
    else {
        return Ok(());
    };
    let capture = capture?;
    let result = async {
        let dir = notes::directory(&ctx.app)?;
        let mut note = notes::Writer::start(
            &dir,
            settings.provider,
            &settings.model,
            &settings.target_language,
            mode,
        )?;
        let session_id = note.meta.id.clone();
        if mode != SessionMode::Record {
            ctx.logs
                .start_session(&session_id, "Phiên", &settings.model, &note.meta.created_at);
        }
        let recording = if mode != SessionMode::Translate {
            Some(Recording::create(
                &notes::recording_path(&dir, &note.meta.id)?,
                capture.sample_rate(),
            )?)
        } else {
            None
        };
        crate::overlay::reset(&ctx.app);
        if note.meta.emit(&ctx.app).is_err() {
            tracing::debug!("Could not emit note identity");
        }
        let run_result = match (translation, recording) {
            (Some((key, mut player)), None) => {
                supervise(
                    ctx,
                    &session_id,
                    &settings,
                    &key,
                    &*capture,
                    &mut player,
                    &mut note,
                )
                .await
            }
            (translation, Some(mut wav)) => {
                let feed = Feed::new(capture.sample_rate());
                let translate = async {
                    if let Some((key, mut player)) = translation {
                        supervise(
                            ctx,
                            &session_id,
                            &settings,
                            &key,
                            &feed,
                            &mut player,
                            &mut note,
                        )
                        .await
                    } else {
                        ctx.change(Phase::Live, None, None, None);
                        ctx.stop.cancelled().await;
                        Ok(())
                    }
                };
                tokio::pin!(translate);
                let outcome = loop {
                    tokio::select! {
                        done = &mut translate => break done,
                        frame = capture.next() => {
                            let frame = frame?;
                            wav.write(&frame)?;
                            if mode == SessionMode::TranslateRecord {
                                feed.push(frame);
                            }
                        }
                    }
                };
                wav.finish()?;
                outcome
            }
            (None, None) => unreachable!(),
        };
        if mode != SessionMode::Record {
            ctx.logs.end_session(&session_id);
        }
        ctx.emit_metrics(-60.0, -60.0, 0, 0);
        run_result
    }
    .await;
    match timeout(Duration::from_millis(450), capture.stop()).await {
        Ok(Ok(())) => {}
        Ok(Err(_)) | Err(_) => tracing::warn!("Capture stop did not complete; dropping stream"),
    }
    result
}

enum RelayExit {
    Stopped,
    Handoff(Box<Live>),
    Disconnected(String),
}

fn backoff_duration(failures: u32, rate_limited: bool) -> Duration {
    let shift = failures.saturating_sub(1).min(5);
    let mut base_ms = (300_u64 << shift).min(8_000);
    if rate_limited {
        base_ms = base_ms.max(2_000);
    }
    let jitter_pct = ((failures.wrapping_mul(37)) % 31) as i64 - 15;
    let adjusted = ((base_ms as i64) * (100 + jitter_pct) / 100).max(200) as u64;
    Duration::from_millis(adjusted)
}

fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into())
}

fn log_setup(ctx: &Context, session_id: &str, settings: &Settings, has_resume: bool, label: &str) {
    let model_id = normalize_model_id(&settings.model);
    let payload = sanitized_setup_payload(settings, &model_id, has_resume);
    let text = pretty(&payload);
    ctx.log(NewLogEntry {
        session_id: session_id.to_owned(),
        direction: LogDirection::Up,
        kind: "setup",
        summary: label.to_owned(),
        bytes: text.len().min(u32::MAX as usize) as u32,
        latency_ms: None,
        level: LogLevel::Ok,
        payload_json: text,
    });
}

async fn supervise(
    ctx: &Context,
    session_id: &str,
    settings: &Settings,
    key: &str,
    capture: &dyn AudioSource,
    player: &mut Option<Player>,
    note: &mut crate::notes::Writer,
) -> Result<(), AppError> {
    let mut resume: Option<String> = None;
    let mut failures = 0u32;
    let mut last_rate_limited = false;
    let mut handoff: Option<Live> = None;
    let mut last_latency: Option<u32> = None;
    loop {
        let (live, is_handoff) = if let Some(next_live) = handoff.take() {
            (next_live, true)
        } else {
            let phase = if failures == 0 {
                Phase::Connecting
            } else {
                Phase::Reconnecting
            };
            ctx.change(phase, None, (failures > 0).then_some(failures), None);
            let setup_label = if resume.is_some() {
                "Nối lại bằng session handle".to_owned()
            } else {
                format!(
                    "model {} · đích {} · giọng {}",
                    settings.model,
                    settings.target_language,
                    match settings.dub_voice {
                        config::DubVoice::Original => "gốc",
                        config::DubVoice::Custom => settings.custom_voice_name.trim(),
                        _ => "cố định",
                    }
                )
            };
            log_setup(ctx, session_id, settings, resume.is_some(), &setup_label);
            let handshake_start = Instant::now();
            let attempt = Live::connect(key, settings, resume.as_deref());
            let Some(result) = ctx.stop.run_until_cancelled(attempt).await else {
                return Ok(());
            };
            match result {
                Ok(conn) => {
                    let handshake_ms =
                        handshake_start.elapsed().as_millis().min(u32::MAX as u128) as u32;
                    ctx.log(NewLogEntry {
                        session_id: session_id.to_owned(),
                        direction: LogDirection::Down,
                        kind: "setupComplete",
                        summary: if failures > 0 {
                            "Đã nối lại phiên".into()
                        } else {
                            "Phiên sẵn sàng".into()
                        },
                        bytes: 20,
                        latency_ms: Some(handshake_ms),
                        level: LogLevel::Ok,
                        payload_json: pretty(&json!({ "setupComplete": {} })),
                    });
                    if failures > 0 {
                        ctx.logs.record_reconnect(session_id);
                    }
                    last_rate_limited = false;
                    (conn, false)
                }
                Err(e) if resume.is_some() => {
                    ctx.log(NewLogEntry {
                        session_id: session_id.to_owned(),
                        direction: LogDirection::Down,
                        kind: "error",
                        summary: "Session handle bị từ chối; mở phiên mới".into(),
                        bytes: 0,
                        latency_ms: None,
                        level: LogLevel::Warn,
                        payload_json: pretty(&json!({ "error": e.error.to_string() })),
                    });
                    resume = None;
                    continue;
                }
                Err(AttemptError {
                    error,
                    retry: true,
                    rate_limited,
                }) => {
                    last_rate_limited = rate_limited;
                    let reason = error.to_string();
                    ctx.log(NewLogEntry {
                        session_id: session_id.to_owned(),
                        direction: LogDirection::Down,
                        kind: "error",
                        summary: reason.clone(),
                        bytes: 0,
                        latency_ms: None,
                        level: LogLevel::Err,
                        payload_json: pretty(&json!({ "error": reason, "retry": true })),
                    });
                    if !settings.auto_reconnect {
                        return Err(error);
                    }
                    failures += 1;
                    if settings.max_reconnect_attempts > 0
                        && failures > u32::from(settings.max_reconnect_attempts)
                    {
                        return Err(AppError::Remote(format!(
                            "Mất kết nối sau {} lần thử: {reason}",
                            settings.max_reconnect_attempts
                        )));
                    }
                    ctx.change(Phase::Reconnecting, None, Some(failures), Some(reason));
                    let delay = backoff_duration(failures, last_rate_limited);
                    tokio::select! {
                        _ = ctx.stop.cancelled() => return Ok(()),
                        _ = sleep(delay) => {}
                        _ = ctx.reconnect_now.notified() => {}
                    }
                    continue;
                }
                Err(AttemptError {
                    error,
                    retry: false,
                    ..
                }) => {
                    let reason = error.to_string();
                    ctx.log(NewLogEntry {
                        session_id: session_id.to_owned(),
                        direction: LogDirection::Down,
                        kind: "error",
                        summary: reason.clone(),
                        bytes: 0,
                        latency_ms: None,
                        level: LogLevel::Err,
                        payload_json: pretty(&json!({ "error": reason, "retry": false })),
                    });
                    return Err(error);
                }
            }
        };

        if !is_handoff && failures > 0 {
            capture.clear_buffer();
        }
        let active = Instant::now();
        ctx.change(Phase::Live, last_latency, None, None);
        let outcome = relay(
            ctx,
            session_id,
            settings,
            key,
            live,
            capture,
            player,
            &mut resume,
            note,
            &mut last_latency,
        )
        .await;
        if active.elapsed() > Duration::from_secs(10) {
            failures = 0;
        }
        if ctx.stop.is_cancelled() {
            return Ok(());
        }
        match outcome {
            Ok(RelayExit::Stopped) => return Ok(()),
            Ok(RelayExit::Handoff(next_live)) => {
                ctx.logs.record_reconnect(session_id);
                failures = 0;
                handoff = Some(*next_live);
                continue;
            }
            Ok(RelayExit::Disconnected(reason)) => {
                if !settings.auto_reconnect {
                    return Err(AppError::Remote(reason));
                }
                failures += 1;
                if settings.max_reconnect_attempts > 0
                    && failures > u32::from(settings.max_reconnect_attempts)
                {
                    return Err(AppError::Remote(format!(
                        "Mất kết nối sau {} lần thử: {reason}",
                        settings.max_reconnect_attempts
                    )));
                }
                ctx.change(Phase::Reconnecting, None, Some(failures), Some(reason));
                let delay = backoff_duration(failures, last_rate_limited);
                tokio::select! {
                    _ = ctx.stop.cancelled() => return Ok(()),
                    _ = sleep(delay) => {}
                    _ = ctx.reconnect_now.notified() => {}
                }
            }
            Err(err @ (AppError::Capture(_) | AppError::Playback(_) | AppError::Notes)) => {
                return Err(err);
            }
            Err(err) => {
                let reason = err.to_string();
                if !settings.auto_reconnect {
                    return Err(err);
                }
                failures += 1;
                if settings.max_reconnect_attempts > 0
                    && failures > u32::from(settings.max_reconnect_attempts)
                {
                    return Err(AppError::Remote(format!(
                        "Mất kết nối sau {} lần thử: {reason}",
                        settings.max_reconnect_attempts
                    )));
                }
                ctx.change(Phase::Reconnecting, None, Some(failures), Some(reason));
                let delay = backoff_duration(failures, last_rate_limited);
                tokio::select! {
                    _ = ctx.stop.cancelled() => return Ok(()),
                    _ = sleep(delay) => {}
                    _ = ctx.reconnect_now.notified() => {}
                }
            }
        }
    }
}

async fn poll_preconnect(
    slot: &mut Option<JoinHandle<Result<Live, AttemptError>>>,
) -> Option<Result<Result<Live, AttemptError>, tokio::task::JoinError>> {
    match slot.as_mut() {
        Some(handle) => Some(handle.await),
        None => std::future::pending().await,
    }
}

#[allow(clippy::too_many_arguments)]
async fn relay(
    ctx: &Context,
    session_id: &str,
    settings: &Settings,
    key: &str,
    live: Live,
    capture: &dyn AudioSource,
    player: &mut Option<Player>,
    resume: &mut Option<String>,
    note: &mut crate::notes::Writer,
    last_latency: &mut Option<u32>,
) -> Result<RelayExit, AppError> {
    let input_rate = live.input_sample_rate();
    let chunk_samples = live.input_chunk_samples();
    let mut rate = Rate::new(capture.sample_rate(), input_rate)
        .map_err(|e| AppError::Capture(e.to_string()))?;
    let mut pcm_queue = VecDeque::with_capacity(chunk_samples * 5);
    let mut first_sent: Option<Instant> = None;
    let mut latency_recorded = last_latency.is_some();

    let (mut tx, mut rx) = live.split();
    let out_q: Arc<Mutex<VecDeque<Vec<u8>>>> = Arc::new(Mutex::new(VecDeque::with_capacity(12)));
    let out_notify = Arc::new(Notify::new());
    let (pong_tx, mut pong_rx) = mpsc::channel::<Bytes>(4);
    let writer_cancel = ctx.stop.child_token();

    let writer_q = Arc::clone(&out_q);
    let writer_notify = Arc::clone(&out_notify);
    let writer_stop = writer_cancel.clone();
    let mut writer_task: JoinHandle<Result<(), AppError>> = tokio::spawn(async move {
        let mut ping_tick = interval(Duration::from_secs(20));
        ping_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        ping_tick.tick().await;
        let outcome = loop {
            tokio::select! {
                _ = writer_stop.cancelled() => break Ok(()),
                _ = writer_notify.notified() => {
                    let batch: Vec<Vec<u8>> = {
                        match writer_q.lock() {
                            Ok(mut q) => q.drain(..).collect(),
                            Err(_) => break Err(AppError::Remote("Lỗi hàng đợi gửi âm thanh".into())),
                        }
                    };
                    let mut failed = None;
                    for pcm in batch {
                        if let Err(err) = tx.send_audio(&pcm).await {
                            failed = Some(err);
                            break;
                        }
                    }
                    if let Some(err) = failed {
                        break Err(err);
                    }
                }
                Some(data) = pong_rx.recv() => {
                    if let Err(err) = tx.pong(data).await {
                        break Err(err);
                    }
                }
                _ = ping_tick.tick() => {
                    if let Err(err) = tx.ping().await {
                        break Err(err);
                    }
                }
            }
        };
        tx.close().await;
        outcome
    });

    let mut last_activity = Instant::now();
    let mut watchdog = interval(Duration::from_secs(5));
    watchdog.set_missed_tick_behavior(MissedTickBehavior::Delay);
    watchdog.tick().await;
    let mut preconnect: Option<JoinHandle<Result<Live, AttemptError>>> = None;

    let mut last_metrics = Instant::now();
    let mut last_out_db = -60.0_f32;
    let mut last_out_at = Instant::now() - Duration::from_secs(1);

    let mut logged_first_audio = false;
    let mut pending_audio_chunks = 0u32;
    let mut pending_audio_bytes = 0u32;
    let mut last_audio_log = Instant::now();

    let exit = loop {
        tokio::select! {
            _ = ctx.stop.cancelled() => break Ok(RelayExit::Stopped),
            data = capture.next() => {
                let frame = data?;
                let last_in_db = rms_db(&frame);
                let samples = rate.push(&frame).map_err(|e| AppError::Capture(e.to_string()))?;
                for s in samples {
                    enqueue(&mut pcm_queue, chunk_samples * 5, s);
                }
                let mut pushed_any = false;
                while pcm_queue.len() >= chunk_samples {
                    let chunk: Vec<f32> = pcm_queue.drain(..chunk_samples).collect();
                    let encoded = encode(&chunk);
                    let byte_len = encoded.len().min(u32::MAX as usize) as u32;
                    if let Ok(mut q) = out_q.lock() {
                        enqueue(&mut q, 12, encoded);
                        pushed_any = true;
                        pending_audio_chunks = pending_audio_chunks.saturating_add(1);
                        pending_audio_bytes = pending_audio_bytes.saturating_add(byte_len);
                    }
                    first_sent.get_or_insert_with(Instant::now);
                }
                if pushed_any {
                    out_notify.notify_one();
                    if !logged_first_audio || last_audio_log.elapsed() >= Duration::from_secs(2) {
                        logged_first_audio = true;
                        let chunks = pending_audio_chunks;
                        let bytes = pending_audio_bytes;
                        pending_audio_chunks = 0;
                        pending_audio_bytes = 0;
                        last_audio_log = Instant::now();
                        ctx.log(NewLogEntry {
                            session_id: session_id.to_owned(),
                            direction: LogDirection::Up,
                            kind: "realtimeInput",
                            summary: format!(
                                "audio/pcm {} kHz · {chunks} cụm ({} ms)",
                                input_rate / 1000,
                                chunks * 100
                            ),
                            bytes,
                            latency_ms: None,
                            level: LogLevel::Ok,
                            payload_json: pretty(&json!({
                                "realtimeInput": {
                                    "audio": format!("<{bytes} byte PCM, đã ẩn>"),
                                    "sampleRate": input_rate,
                                    "chunks": chunks
                                }
                            })),
                        });
                    }
                }
                if last_metrics.elapsed() >= Duration::from_millis(120) {
                    last_metrics = Instant::now();
                    let (buffered_ms, underruns) = player.as_ref().map_or((0, 0), Player::metrics);
                    let out_db = if last_out_at.elapsed() > Duration::from_millis(350) {
                        -60.0
                    } else {
                        last_out_db
                    };
                    ctx.emit_metrics(last_in_db, out_db, buffered_ms, underruns);
                }
            }
            incoming = rx.recv() => {
                last_activity = Instant::now();
                match incoming {
                    Ok(Incoming::Gemini(response, frame_bytes)) => {
                        let parsed = match crate::live::events(*response) {
                            Ok(ev) => ev,
                            Err(err) => {
                                let msg = err.to_string();
                                ctx.log(NewLogEntry {
                                    session_id: session_id.to_owned(),
                                    direction: LogDirection::Down,
                                    kind: "error",
                                    summary: msg.clone(),
                                    bytes: frame_bytes.min(u32::MAX as usize) as u32,
                                    latency_ms: None,
                                    level: LogLevel::Err,
                                    payload_json: pretty(&json!({ "error": msg })),
                                });
                                break Ok(RelayExit::Disconnected(msg));
                            }
                        };
                        let frame_b = frame_bytes.min(u32::MAX as usize) as u32;
                        for event in parsed {
                            match event {
                                Event::Audio(samples) => {
                                    // A caption-only session never opens a device or queues translated PCM.
                                    let Some(player) = player.as_mut() else { continue; };
                                    let elapsed = first_sent.map(|t| {
                                        t.elapsed().as_millis().min(u32::MAX as u128) as u32
                                    });
                                    if !latency_recorded && elapsed.is_some() {
                                        *last_latency = elapsed;
                                        ctx.change(Phase::Live, elapsed, None, None);
                                        latency_recorded = true;
                                    }
                                    last_out_db = rms_db(&samples);
                                    last_out_at = Instant::now();
                                    let dur_ms = (samples.len() as u64 * 1000 / 24_000) as u32;
                                    let pcm_bytes = (samples.len() * 2).min(u32::MAX as usize) as u32;
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "modelTurn",
                                        summary: format!("audio/pcm 24 kHz · {dur_ms} ms"),
                                        bytes: pcm_bytes,
                                        latency_ms: *last_latency,
                                        level: LogLevel::Ok,
                                        payload_json: pretty(&json!({
                                            "serverContent": {
                                                "modelTurn": {
                                                    "parts": [{ "inlineData": format!("<{pcm_bytes} byte PCM, đã ẩn>") }]
                                                }
                                            }
                                        })),
                                    });
                                    player.push(&samples)?;
                                }
                                Event::Text(mut caption) => {
                                    if settings.captions_only() && !latency_recorded
                                        && crate::output_policy::is_translated_caption(caption.source, caption.turn_end, &caption.text) {
                                        if let Some(first) = first_sent {
                                            let elapsed = Some(first.elapsed().as_millis().min(u32::MAX as u128) as u32);
                                            *last_latency = elapsed;
                                            latency_recorded = true;
                                            ctx.change(Phase::Live, elapsed, None, None);
                                        }
                                    }
                                    caption.offset_ms = Some(note.elapsed_ms());
                                    note.append(&caption)?;
                                    crate::overlay::caption(&ctx.app, &caption);
                                    if caption.emit(&ctx.app).is_err() {
                                        tracing::debug!("Could not emit caption");
                                    }
                                    if caption.turn_end {
                                        ctx.log(NewLogEntry {
                                            session_id: session_id.to_owned(),
                                            direction: LogDirection::Down,
                                            kind: "turnComplete",
                                            summary: "Kết thúc lượt".into(),
                                            bytes: frame_b.min(128),
                                            latency_ms: None,
                                            level: LogLevel::Ok,
                                            payload_json: pretty(&json!({ "serverContent": { "turnComplete": true } })),
                                        });
                                    } else {
                                        let kind = if caption.source { "inputTranscription" } else { "outputTranscription" };
                                        let chars = caption.text.chars().count();
                                        ctx.log(NewLogEntry {
                                            session_id: session_id.to_owned(),
                                            direction: LogDirection::Down,
                                            kind,
                                            summary: format!("<{chars} ký tự, đã ẩn>{}", if caption.finished { " · hoàn tất" } else { "" }),
                                            bytes: caption.text.len().min(u32::MAX as usize) as u32,
                                            latency_ms: if caption.source { None } else { *last_latency },
                                            level: LogLevel::Ok,
                                            payload_json: pretty(&json!({
                                                "serverContent": {
                                                    kind: {
                                                        "text": format!("<{chars} ký tự, đã ẩn>"),
                                                        "finished": caption.finished
                                                    }
                                                }
                                            })),
                                        });
                                    }
                                }
                                Event::ResetPlayback => {
                                    if settings.interrupt_playback {
                                        if let Some(player) = player.as_mut() {
                                            player.clear();
                                        }
                                    }
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "interrupted",
                                        summary: if settings.captions_only() {
                                            "Nguồn nói chen · chỉ phụ đề".into()
                                        } else if settings.interrupt_playback {
                                            "Nguồn nói chen · đã cắt tiếng dịch".into()
                                        } else {
                                            "Nguồn nói chen · giữ nguyên tiếng dịch".into()
                                        },
                                        bytes: 64,
                                        latency_ms: None,
                                        level: LogLevel::Warn,
                                        payload_json: pretty(&json!({ "serverContent": { "interrupted": true } })),
                                    });
                                }
                                Event::Resume(handle) => {
                                    let resumable = handle.is_some();
                                    *resume = handle;
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "sessionResumption",
                                        summary: if resumable {
                                            "Cập nhật session handle".into()
                                        } else {
                                            "Phiên chưa thể nối lại".into()
                                        },
                                        bytes: 96,
                                        latency_ms: None,
                                        level: LogLevel::Ok,
                                        payload_json: pretty(&json!({
                                            "sessionResumptionUpdate": {
                                                "resumable": resumable,
                                                "newHandle": if resumable { "<đã ẩn>" } else { "" }
                                            }
                                        })),
                                    });
                                }
                                Event::Usage(usage) => {
                                    let p = usage.prompt_token_count.unwrap_or(0);
                                    let r = usage.response_token_count.unwrap_or(0);
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "usageMetadata",
                                        summary: format!("prompt {p} · response {r} token"),
                                        bytes: 160,
                                        latency_ms: None,
                                        level: LogLevel::Ok,
                                        payload_json: pretty(&json!({ "usageMetadata": usage })),
                                    });
                                }
                                Event::GoAway(time_left) => {
                                    let left = time_left.as_deref().unwrap_or("sắp hết");
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "goAway",
                                        summary: format!("Server sắp đóng kết nối · còn {left}"),
                                        bytes: 64,
                                        latency_ms: None,
                                        level: LogLevel::Warn,
                                        payload_json: pretty(&json!({ "goAway": { "timeLeft": left } })),
                                    });
                                    if preconnect.is_none() {
                                        let next_key = key.to_owned();
                                        let next_settings = settings.clone();
                                        let next_resume = resume.clone();
                                        preconnect = Some(tokio::spawn(async move {
                                            Live::connect(
                                                &next_key,
                                                &next_settings,
                                                next_resume.as_deref(),
                                            )
                                            .await
                                        }));
                                    }
                                }
                            }
                        }
                    }
                    Ok(Incoming::Realtime(value, frame_bytes)) => {
                        let parsed = match crate::live::realtime_events(&value) {
                            Ok(ev) => ev,
                            Err(err) => {
                                let msg = err.to_string();
                                ctx.log(NewLogEntry {
                                    session_id: session_id.to_owned(),
                                    direction: LogDirection::Down,
                                    kind: "error",
                                    summary: msg.clone(),
                                    bytes: frame_bytes.min(u32::MAX as usize) as u32,
                                    latency_ms: None,
                                    level: LogLevel::Err,
                                    payload_json: pretty(&json!({ "error": msg })),
                                });
                                break Ok(RelayExit::Disconnected(msg));
                            }
                        };
                        let frame_b = frame_bytes.min(u32::MAX as usize) as u32;
                        for event in parsed {
                            match event {
                                Event::Audio(samples) => {
                                    // A caption-only session never opens a device or queues translated PCM.
                                    let Some(player) = player.as_mut() else { continue; };
                                    let elapsed = first_sent.map(|t| {
                                        t.elapsed().as_millis().min(u32::MAX as u128) as u32
                                    });
                                    if !latency_recorded && elapsed.is_some() {
                                        *last_latency = elapsed;
                                        ctx.change(Phase::Live, elapsed, None, None);
                                        latency_recorded = true;
                                    }
                                    last_out_db = rms_db(&samples);
                                    last_out_at = Instant::now();
                                    let dur_ms = (samples.len() as u64 * 1000 / 24_000) as u32;
                                    let pcm_bytes = (samples.len() * 2).min(u32::MAX as usize) as u32;
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "modelTurn",
                                        summary: format!("audio/pcm 24 kHz · {dur_ms} ms"),
                                        bytes: pcm_bytes,
                                        latency_ms: *last_latency,
                                        level: LogLevel::Ok,
                                        payload_json: pretty(&json!({
                                            "type": "response.output_audio.delta",
                                            "delta": format!("<{pcm_bytes} byte PCM, đã ẩn>")
                                        })),
                                    });
                                    player.push(&samples)?;
                                }
                                Event::Text(mut caption) => {
                                    if settings.captions_only() && !latency_recorded
                                        && crate::output_policy::is_translated_caption(caption.source, caption.turn_end, &caption.text) {
                                        if let Some(first) = first_sent {
                                            let elapsed = Some(first.elapsed().as_millis().min(u32::MAX as u128) as u32);
                                            *last_latency = elapsed;
                                            latency_recorded = true;
                                            ctx.change(Phase::Live, elapsed, None, None);
                                        }
                                    }
                                    caption.offset_ms = Some(note.elapsed_ms());
                                    note.append(&caption)?;
                                    crate::overlay::caption(&ctx.app, &caption);
                                    if caption.emit(&ctx.app).is_err() {
                                        tracing::debug!("Could not emit caption");
                                    }
                                    if caption.turn_end {
                                        ctx.log(NewLogEntry {
                                            session_id: session_id.to_owned(),
                                            direction: LogDirection::Down,
                                            kind: "turnComplete",
                                            summary: "Kết thúc lượt".into(),
                                            bytes: frame_b.min(128),
                                            latency_ms: None,
                                            level: LogLevel::Ok,
                                            payload_json: pretty(&json!({ "type": "response.done" })),
                                        });
                                    } else {
                                        let kind = if caption.source { "inputTranscription" } else { "outputTranscription" };
                                        let chars = caption.text.chars().count();
                                        ctx.log(NewLogEntry {
                                            session_id: session_id.to_owned(),
                                            direction: LogDirection::Down,
                                            kind,
                                            summary: format!("<{chars} ký tự, đã ẩn>{}", if caption.finished { " · hoàn tất" } else { "" }),
                                            bytes: caption.text.len().min(u32::MAX as usize) as u32,
                                            latency_ms: if caption.source { None } else { *last_latency },
                                            level: LogLevel::Ok,
                                            payload_json: pretty(&json!({
                                                "kind": kind,
                                                "text": format!("<{chars} ký tự, đã ẩn>"),
                                                "finished": caption.finished
                                            })),
                                        });
                                    }
                                }
                                Event::ResetPlayback => {
                                    if settings.interrupt_playback {
                                        if let Some(player) = player.as_mut() {
                                            player.clear();
                                        }
                                    }
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "interrupted",
                                        summary: if settings.captions_only() {
                                            "Nguồn nói chen · chỉ phụ đề".into()
                                        } else if settings.interrupt_playback {
                                            "Nguồn nói chen · đã cắt tiếng dịch".into()
                                        } else {
                                            "Nguồn nói chen · giữ nguyên tiếng dịch".into()
                                        },
                                        bytes: 64,
                                        latency_ms: None,
                                        level: LogLevel::Warn,
                                        payload_json: pretty(&json!({ "type": "input_audio_buffer.speech_started" })),
                                    });
                                }
                                Event::Usage(usage) => {
                                    let p = usage.prompt_token_count.unwrap_or(0);
                                    let r = usage.response_token_count.unwrap_or(0);
                                    ctx.log(NewLogEntry {
                                        session_id: session_id.to_owned(),
                                        direction: LogDirection::Down,
                                        kind: "usageMetadata",
                                        summary: format!("prompt {p} · response {r} token"),
                                        bytes: 160,
                                        latency_ms: None,
                                        level: LogLevel::Ok,
                                        payload_json: pretty(&json!({ "usageMetadata": usage })),
                                    });
                                }
                                Event::Resume(_) | Event::GoAway(_) => {}
                            }
                        }
                    }
                    Ok(Incoming::Ping(data)) => {
                        let _ = pong_tx.try_send(data);
                    }
                    Ok(Incoming::Pong) => {}
                    Ok(Incoming::Closed(info)) => {
                        let formatted = format_close_reason(&info);
                        let is_normal = matches!(info.code, Some(1000 | 1001));
                        ctx.log(NewLogEntry {
                            session_id: session_id.to_owned(),
                            direction: LogDirection::Down,
                            kind: "close",
                            summary: formatted.clone(),
                            bytes: 64,
                            latency_ms: None,
                            level: if is_normal { LogLevel::Warn } else { LogLevel::Err },
                            payload_json: pretty(&json!({
                                "close": {
                                    "code": info.code,
                                    "reason": info.reason
                                }
                            })),
                        });
                        if let Some(handle) = preconnect.take() {
                            if handle.is_finished() {
                                if let Ok(Ok(next_live)) = handle.await {
                                    break Ok(RelayExit::Handoff(Box::new(next_live)));
                                }
                            } else {
                                handle.abort();
                            }
                        }
                        break Ok(RelayExit::Disconnected(formatted));
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        ctx.log(NewLogEntry {
                            session_id: session_id.to_owned(),
                            direction: LogDirection::Down,
                            kind: "error",
                            summary: msg.clone(),
                            bytes: 0,
                            latency_ms: None,
                            level: LogLevel::Err,
                            payload_json: pretty(&json!({ "error": msg })),
                        });
                        break Ok(RelayExit::Disconnected(msg));
                    }
                }
            }
            Some(joined) = poll_preconnect(&mut preconnect) => {
                preconnect = None;
                match joined {
                    Ok(Ok(next_live)) => {
                        ctx.log(NewLogEntry {
                            session_id: session_id.to_owned(),
                            direction: LogDirection::Up,
                            kind: "reconnect",
                            summary: "Chuyển kết nối liền mạch (GoAway)".into(),
                            bytes: 0,
                            latency_ms: None,
                            level: LogLevel::Ok,
                            payload_json: pretty(&json!({ "handoff": true })),
                        });
                        break Ok(RelayExit::Handoff(Box::new(next_live)));
                    }
                    Ok(Err(_)) | Err(_) => {
                        ctx.log(NewLogEntry {
                            session_id: session_id.to_owned(),
                            direction: LogDirection::Up,
                            kind: "reconnect",
                            summary: "Mở kết nối dự phòng thất bại; giữ socket hiện tại".into(),
                            bytes: 0,
                            latency_ms: None,
                            level: LogLevel::Warn,
                            payload_json: pretty(&json!({ "handoff": false })),
                        });
                    }
                }
            }
            writer_done = &mut writer_task => {
                match writer_done {
                    Ok(Err(err)) => {
                        let msg = err.to_string();
                        ctx.log(NewLogEntry {
                            session_id: session_id.to_owned(),
                            direction: LogDirection::Up,
                            kind: "error",
                            summary: msg.clone(),
                            bytes: 0,
                            latency_ms: None,
                            level: LogLevel::Err,
                            payload_json: pretty(&json!({ "writerError": msg })),
                        });
                        break Ok(RelayExit::Disconnected(msg));
                    }
                    Err(_) => break Ok(RelayExit::Disconnected("Luồng gửi âm thanh bị dừng".into())),
                    Ok(Ok(())) => break Ok(RelayExit::Stopped),
                }
            }
            _ = watchdog.tick() => {
                if last_activity.elapsed() > Duration::from_secs(45) {
                    let msg = "Mất phản hồi từ máy chủ (45 s)".to_owned();
                    ctx.log(NewLogEntry {
                        session_id: session_id.to_owned(),
                        direction: LogDirection::Down,
                        kind: "error",
                        summary: msg.clone(),
                        bytes: 0,
                        latency_ms: None,
                        level: LogLevel::Err,
                        payload_json: pretty(&json!({ "watchdogTimeoutSec": 45 })),
                    });
                    break Ok(RelayExit::Disconnected(msg));
                }
            }
        }
    };

    writer_cancel.cancel();
    if !writer_task.is_finished()
        && timeout(Duration::from_millis(300), &mut writer_task)
            .await
            .is_err()
    {
        writer_task.abort();
    }
    if let Some(handle) = preconnect {
        handle.abort();
    }
    exit
}
