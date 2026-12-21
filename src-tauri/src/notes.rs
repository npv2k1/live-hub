use crate::{error::AppError, events::Caption, providers::ProviderId};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager as _};
use tauri_specta::Event;

#[derive(Clone, Deserialize, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct NoteRef {
    pub id: String,
    pub created_at: String,
    pub provider: ProviderId,
    pub model: String,
    pub target_language: String,
    #[serde(default)]
    pub mode: SessionMode,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SessionMode {
    #[default]
    Translate,
    Record,
    TranslateRecord,
}

#[derive(Serialize, Type)]
pub struct Note {
    pub meta: NoteRef,
    pub captions: Vec<Caption>,
}

pub fn directory(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path()
        .app_local_data_dir()
        .map(|p| p.join("notes"))
        .map_err(|_| AppError::Notes)
}

struct NoteFile {
    file: File,
}
pub struct Writer {
    pub meta: NoteRef,
    stream: NoteFile,
    started: std::time::Instant,
}

impl Writer {
    pub fn start(
        dir: &Path,
        provider: ProviderId,
        model: &str,
        target_language: &str,
        mode: SessionMode,
    ) -> Result<Self, AppError> {
        fs::create_dir_all(dir).map_err(|_| AppError::Notes)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| AppError::Notes)?
            .as_millis()
            .to_string();
        for attempt in 0..1000 {
            let id = format!("{stamp}-{attempt:03}");
            let meta = NoteRef {
                id,
                created_at: stamp.clone(),
                provider,
                model: model.into(),
                target_language: target_language.into(),
                mode,
            };
            let mut options = OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(path_for(dir, &meta.id)?) {
                Ok(file) => {
                    let mut stream = NoteFile { file };
                    stream.line(&meta)?;
                    return Ok(Self {
                        meta,
                        stream,
                        started: std::time::Instant::now(),
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(AppError::Notes),
            }
        }
        Err(AppError::Notes)
    }
    pub fn elapsed_ms(&self) -> u32 {
        self.started.elapsed().as_millis().min(u32::MAX as u128) as u32
    }

    pub fn append(&mut self, caption: &Caption) -> Result<(), AppError> {
        self.stream.line(caption)
    }
}

impl NoteFile {
    fn line(&mut self, data: &impl Serialize) -> Result<(), AppError> {
        let mut json = serde_json::to_vec(data).map_err(|_| AppError::Notes)?;
        json.push(b'\n');
        self.file.write_all(&json).map_err(|_| AppError::Notes)
    }
}

pub fn recording_path(dir: &Path, id: &str) -> Result<PathBuf, AppError> {
    Ok(path_for(dir, id)?.with_extension("wav"))
}

fn path_for(dir: &Path, id: &str) -> Result<PathBuf, AppError> {
    let (stamp, suffix) = id.split_once('-').ok_or(AppError::Notes)?;
    if !(10..=18).contains(&stamp.len())
        || suffix.len() != 3
        || !stamp
            .bytes()
            .chain(suffix.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return Err(AppError::Notes);
    }
    Ok(dir.join(format!("{id}.jsonl")))
}

fn header(reader: &mut impl BufRead) -> Result<NoteRef, AppError> {
    let mut first = String::new();
    reader.read_line(&mut first).map_err(|_| AppError::Notes)?;
    serde_json::from_str(&first).map_err(|_| AppError::Notes)
}

pub fn list(dir: &Path) -> Result<Vec<NoteRef>, AppError> {
    let files = match fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(AppError::Notes),
    };
    let mut result = Vec::new();
    for entry in files.flatten() {
        let p = entry.path();
        if p.extension().is_none_or(|ext| ext != "jsonl")
            || !entry.file_type().is_ok_and(|t| t.is_file())
        {
            continue;
        }
        if let Ok(f) = File::open(&p) {
            if let Ok(note) = header(&mut BufReader::new(f)) {
                if path_for(dir, &note.id).is_ok_and(|expected| expected == p) {
                    result.push(note);
                }
            }
        }
    }
    result.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(result)
}

pub fn read(dir: &Path, id: &str) -> Result<Note, AppError> {
    let path = path_for(dir, id)?;
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(AppError::Notes);
    }
    let file = File::open(path).map_err(|_| AppError::Notes)?;
    read_note(BufReader::new(file), id)
}

pub fn delete(dir: &Path, id: &str) -> Result<(), AppError> {
    let path = path_for(dir, id)?;
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(AppError::Notes);
    }
    fs::remove_file(&path).map_err(|_| AppError::Notes)?;
    let wav = path.with_extension("wav");
    match fs::remove_file(wav) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(AppError::Notes),
    }
}

fn read_note(mut reader: impl BufRead, id: &str) -> Result<Note, AppError> {
    let meta = header(&mut reader)?;
    if meta.id != id {
        return Err(AppError::Notes);
    }
    let mut captions = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).map_err(|_| AppError::Notes)? == 0 {
            break;
        }
        if !line.ends_with('\n') {
            break;
        } // recover all complete records after interrupted write
        captions.push(serde_json::from_str(&line).map_err(|_| AppError::Notes)?);
    }
    Ok(Note { meta, captions })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn durable_note_has_no_caption_window_and_recovers_partial_tail() {
        let id = "1797695524870-000";
        let mut content=format!("{{\"id\":\"{id}\",\"createdAt\":\"1797695524870\",\"provider\":\"gemini\",\"model\":\"gemini-4-live-translate\",\"targetLanguage\":\"vi\"}}\n");
        for n in 0..999 {
            content.push_str(&format!(
                "{{\"source\":{},\"text\":\"Đoạn {n}\",\"finished\":true,\"turnEnd\":false}}\n",
                n % 2 == 0
            ));
        }
        content.push_str("{\"source\":");
        let notes = read_note(content.as_bytes(), id).unwrap();
        assert_eq!(notes.captions.len(), 999);
        assert_eq!(notes.captions[0].text, "Đoạn 0");
        assert_eq!(notes.captions[998].text, "Đoạn 998");
        assert!(!notes.captions[1].source);
    }
    #[test]
    fn writes_and_loads_transcripts_for_both_languages() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("livehub-note-{}-{unique}", std::process::id()));
        let mut note = Writer::start(
            &root,
            ProviderId::Gemini,
            "gemini-4-live-translate",
            "vi",
            SessionMode::Translate,
        )
        .unwrap();
        for (source, text) in [(true, "Hello"), (false, "Xin chào")] {
            note.append(&Caption {
                source,
                text: text.into(),
                finished: true,
                turn_end: false,
                offset_ms: None,
            })
            .unwrap();
        }
        let id = note.meta.id.clone();
        drop(note);
        let list = list(&root).unwrap();
        let actual = read(&root, &id).unwrap();
        assert_eq!(list[0].id, id);
        assert_eq!(actual.captions.len(), 2);
        assert_eq!(actual.captions[0].text, "Hello");
        assert_eq!(actual.captions[1].text, "Xin chào");
        assert_eq!(actual.meta.model, "gemini-4-live-translate");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_ids_that_are_not_inside_note_directory() {
        for id in [
            "../secrets",
            "/abs/123-000",
            "1797695524870-abc",
            "1797695524870-000.jsonl",
        ] {
            assert!(path_for(Path::new("/notes"), id).is_err());
        }
        assert!(path_for(Path::new("/notes"), "1797695524870-000").is_ok());
    }

    #[test]
    fn deletes_note_and_companion_recording_safely() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("livehub-del-{}-{unique}", std::process::id()));
        let note = Writer::start(
            &root,
            ProviderId::Gemini,
            "gemini-4-live-translate",
            "vi",
            SessionMode::TranslateRecord,
        )
        .unwrap();
        let id = note.meta.id.clone();
        drop(note);
        let wav = recording_path(&root, &id).unwrap();
        fs::write(&wav, b"fake").unwrap();

        assert!(delete(&root, "../escape").is_err());
        delete(&root, &id).unwrap();
        assert!(!path_for(&root, &id).unwrap().exists());
        assert!(!wav.exists());
        assert!(delete(&root, &id).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
