"""Visual smoke of the bundled webview UI, with synthetic IPC only.

Usage: python scripts/cloud-preview.py [output-dir]
Needs Python playwright and Chromium installed in the preview environment.
No Tauri runtime, Keychain, audio device, or network provider is used.
"""
from contextlib import contextmanager
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
import argparse
import os

from playwright.sync_api import expect, sync_playwright

DEMO = r"""
() => {
  const fake = 'SYNTHETIC_PREVIEW_ONLY';
  const models=[{id:'gemini-4-live-translate',label:'Gemini 4 Live Translate'},{id:'gemini-3.5-live-translate-preview',label:'Gemini 3.5 Live Translate (Preview)'}];
  const settings = {
    provider:'gemini',model:models[0].id,gatewayUrl:'',gatewayAuth:'bearer',audioMode:'dubOnly',
    dubVoice:'kore',customVoiceName:'',systemInstruction:'',glossary:'',translationRegister:'auto',
    inputTranscription:true,outputTranscription:true,playbackDelayMs:1500,jitterBufferMs:160,
    backgroundGain:.15,interruptPlayback:false,targetLanguage:'vi',sourceApp:'com.apple.QuickTimePlayerX',
    outputDevice:null,gain:.85,echoTargetLanguage:false,autoReconnect:true,maxReconnectAttempts:12,
    sessionResumption:true,contextWindowCompression:false,compressionTriggerTokens:null,
    compressionTargetTokens:null,activityHandling:'default',vadEnabled:true,
    startOfSpeechSensitivity:'default',endOfSpeechSensitivity:'default',prefixPaddingMs:null,silenceDurationMs:null
  };
  let phase = 'idle', credential = 'missing', saved = 0;
  const callbacks = new Map(), events = new Map();
  let next = 1;
  const makeNote = (date, captions = []) => {
    const ms = Date.parse(date).toString();
    return {meta:{id:ms+'-000',createdAt:ms,provider:settings.provider,model:settings.model,targetLanguage:settings.targetLanguage,mode:'translate'},captions};
  };
  const sample = Array.from({length:60},(_,i)=>({source:i%2===0,text:'Mẫu lưu trữ '+(i+1),finished:true,turnEnd:false,offsetMs:i*2000}));
  const notes = [makeNote('2026-12-19T09:20:00+07:00',sample),
    makeNote('2026-12-18T17:45:00+07:00',sample)];
  let recording = null;
  const send = (event, payload) => {
    for (const id of events.get(event) ?? []) {
      callbacks.get(id)?.({ event, id, payload });
    }
  };
  function caption(source, text, finished = true) {
    const message={source,text,finished,turnEnd:false,offsetMs:1200};
    recording?.captions.push(message);
    send('caption',message);
  }
  const statusPayload = (p) => ({phase:p,latencyMs:p==='live'?1180:null,reconnectAttempt:null,detail:null});
  window.__TAURI_INTERNALS__ = {
    transformCallback(fn) { const id = next++; callbacks.set(id, fn); return id; },
    async invoke(cmd, arg = {}) {
      switch (cmd) {
        case 'plugin:event|listen': {
          events.set(arg.event, [...(events.get(arg.event) ?? []),arg.handler]);
          return arg.handler;
        }
        case 'plugin:event|unlisten': return null;
        case 'provider_catalog': return [{id:'gemini',label:'Google Gemini',models}];
        case 'list_notes': return notes.map(n=>n.meta);
        case 'read_note': {
          const record=notes.find(n=>n.meta.id===arg.id);
          if (!record) throw {code:'notes'};
          return structuredClone(record);
        }
        case 'delete_note': {
          const idx = notes.findIndex(n => n.meta.id === arg.id);
          if (idx === -1) throw {code:'notes'};
          notes.splice(idx, 1);
          return null;
        }
        case 'set_session_gain': settings.gain = arg.gain; return null;
        case 'reconnect_session': return null;
        case 'get_request_logs': return {sessions: [], entries: []};
        case 'clear_request_logs': return null;
        case 'export_request_logs': return '/tmp/preview-request-log.jsonl';
        case 'get_settings': return {...settings};
        case 'set_settings': Object.assign(settings, arg.value); return null;
        case 'has_capture_permission': return true;
        case 'list_capturable_apps': return [
          {id:'com.apple.QuickTimePlayerX',label:'QuickTime Player'},
          {id:'com.google.Chrome',label:'Google Chrome'}];
        case 'list_output_devices': return [{id:'fake-speakers',label:'MacBook Pro Speakers'}];
        case 'get_status': return statusPayload(phase);
        case 'credential_status': return credential;
        case 'save_credential':
          if (arg.key !== fake) throw {code:'settings', detail:'Chỉ chấp nhận key giả trong preview'};
          saved++; credential = 'keychain'; return credential;
        case 'remove_credential': credential = 'missing'; return credential;
        case 'start_session':
          if (credential === 'missing') {
            send('session-status', statusPayload('failed'));
            send('session-error', {error:{code:'missingKey'}});
            return null;
          }
          recording=makeNote('2026-12-19T10:42:00+07:00');
          notes.unshift(recording);
          send('note-ref',recording.meta);
          phase = 'live';
          send('session-status', statusPayload(phase));
          caption(true,'The meeting starts in ten minutes.');
          caption(false,'Cuộc họp bắt đầu sau mười phút.');
          caption(true,'Please bring your laptop and headphones.');
          caption(false,'Vui lòng mang theo máy tính và tai nghe.');
          caption(true,'I will share the agenda on screen.',false);
          caption(false,'Tôi sẽ chia sẻ chương trình họp trên màn hình.',false);
          return null;
        case 'stop_session':
          phase = 'idle'; send('session-status', statusPayload(phase)); return null;
        default: throw new Error('Unexpected mock command: ' + cmd);
      }
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener(event, id) { events.set(event, (events.get(event) ?? []).filter(n => n !== id)); }
  };
  window.previewSaves = () => saved;
}
"""

class QuietServer(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


@contextmanager
def web_server(dist):
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietServer, directory=dist)) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}"
        finally:
            server.shutdown()


def capture(output):
    folder = Path(__file__).resolve().parents[1] / "dist"
    if not (folder / "index.html").is_file():
        raise RuntimeError("Build the Vite frontend before making previews.")
    with web_server(str(folder)) as url, sync_playwright() as manager:
        launch = {"headless": True, "args": ["--disable-dev-shm-usage"]}
        if os.environ.get("CHROMIUM_PATH"):
            launch["executable_path"] = os.environ["CHROMIUM_PATH"]
        browser = manager.chromium.launch(**launch)
        context = browser.new_context(viewport={"width": 1280, "height": 890}, device_scale_factor=1, timezone_id="Asia/Ho_Chi_Minh")
        bad = []
        def block_external(route):
            if route.request.url.startswith(url + "/"):
                route.continue_()
            else:
                bad.append(route.request.url.split("?")[0])
                route.abort()
        context.route("**/*", block_external)
        context.add_init_script(f"({DEMO})();")
        page = context.new_page()
        page.set_default_timeout(6000)
        errors = []
        page.on("pageerror", lambda error: errors.append(error.message))
        page.goto(url, wait_until="networkidle")
        page.evaluate("""() => {
            const label=document.createElement('div');
            label.textContent='PREVIEW CLOUD  /  DỮ LIỆU MÔ PHỎNG';
            Object.assign(label.style,{position:'fixed',bottom:'14px',right:'17px',zIndex:'9999',
                border:'1px solid #395649',borderRadius:'8px',background:'#14251e',
                color:'#b0d9bf',font:'600 11px system-ui',letterSpacing:'.1em',padding:'7px 10px'});
            document.body.append(label);
        }""")
        page.get_by_role("button", name="Bắt đầu dịch").click()
        modal = page.get_by_role("dialog")
        expect(modal).to_be_visible()
        page.get_by_role("button", name="Kiểm tra", exact=True).click()
        expect(modal.get_by_text("Chưa lưu API key", exact=True)).to_be_visible()
        key = modal.get_by_label("Gemini API key", exact=True)
        key.fill("SYNTHETIC_PREVIEW_ONLY")
        expect(key).to_have_attribute("type", "password")
        page.get_by_role("button", name="Hiện key").click()
        expect(key).to_have_attribute("type", "text")
        page.get_by_role("button", name="Ẩn key").click()
        page.get_by_role("button", name="Lưu vào Keychain").click()
        expect(key).to_have_value("")
        expect(modal.get_by_text("Đã lưu trong Keychain", exact=True)).to_be_visible()
        assert page.evaluate("window.previewSaves()") == 1
        page.get_by_role("button", name="Đóng màn cấu hình").click()
        page.get_by_label("Model", exact=True).select_option("gemini-4-live-translate")
        page.get_by_role("button", name="Lưu cài đặt", exact=True).click()
        expect(page.get_by_role("button", name="Lưu cài đặt", exact=True)).to_be_disabled()
        expect(page.get_by_label("Model", exact=True)).to_have_value("gemini-4-live-translate")
        page.screenshot(path=output / "LiveHub-preview-02-cai-dat-provider.png", animations="disabled")
        page.get_by_role("button", name="Quay lại note").click()
        expect(page.get_by_text("Mẫu lưu trữ 2", exact=True)).to_be_visible()
        expect(page.get_by_text("Mẫu lưu trữ 60", exact=True)).to_be_attached()
        page.get_by_role("button", name="Bắt đầu dịch").click()
        expect(page.get_by_text("Cuộc họp bắt đầu sau mười phút.", exact=True)).to_be_visible()
        expect(page.get_by_role("button", name="Dừng phiên")).to_be_enabled()
        page.get_by_role("button", name="Cả hai", exact=True).click()
        expect(page.get_by_text("The meeting starts in ten minutes.", exact=True)).to_be_visible()
        page.screenshot(path=output / "LiveHub-preview-01-note.png", animations="disabled")
        page.get_by_role("button", name="Dừng phiên").click()
        expect(page.get_by_text("Lưu trên máy", exact=True)).to_be_visible()
        page.get_by_role("button", name="Cài đặt", exact=True).click()
        page.get_by_role("button", name="Quản lý API key").click()
        page.get_by_role("button", name="Xóa key đã lưu").click()
        page.get_by_role("button", name="Hủy", exact=True).click()
        expect(modal.get_by_text("Đã lưu trong Keychain", exact=True)).to_be_visible()
        page.get_by_role("button", name="Xóa key đã lưu").click()
        page.get_by_role("button", name="Xác nhận xóa").click()
        expect(modal.get_by_text("Chưa lưu API key", exact=True)).to_be_visible()
        assert not errors, errors
        assert not bad, bad
        context.close()
        browser.close()
        print("Browser preview: model selection, key setup, start/stop, full note archive PASS; zero external requests.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    config = parser.parse_args()
    config.output.mkdir(parents=True, exist_ok=True)
    capture(config.output)
