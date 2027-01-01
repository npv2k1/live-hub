// Presentation-only state. The full bilingual history is saved by notes::Writer.
#[derive(Default)]
pub(super) struct CaptionText {
    turn: String,
    pending: String,
    last: String,
    start_ms: Option<u32>,
}

fn tail(text: &str, limit: usize) -> &str {
    text.char_indices()
        .rev()
        .nth(limit.saturating_sub(1))
        .map_or(text, |(start, _)| &text[start..])
}

impl CaptionText {
    fn commit(&mut self) {
        if !self.pending.trim().is_empty() {
            self.last = self.pending.trim().to_owned();
        }
        self.pending.clear();
        self.start_ms = None;
    }

    pub(super) fn push(&mut self, text: &str, finished: bool, offset_ms: Option<u32>) {
        // Providers may send deltas or a snapshot of the current turn.
        let delta = text.strip_prefix(&self.turn).unwrap_or(text);
        let elapsed = offset_ms
            .zip(self.start_ms)
            .map_or(0, |(now, start)| now.saturating_sub(start));
        let boundary = self.pending.ends_with(['.', '!', '?', '。', '！', '？'])
            || self.pending.ends_with(char::is_whitespace)
            || delta.starts_with(char::is_whitespace);
        if !delta.trim().is_empty() && (elapsed >= 8000 || (elapsed >= 5000 && boundary)) {
            self.commit();
        }
        if self.pending.trim().is_empty() && !delta.trim().is_empty() {
            self.start_ms = offset_ms;
        }
        self.pending.push_str(delta);
        self.turn.push_str(delta);
        self.pending = tail(&self.pending, 240).to_owned();
        self.turn = tail(&self.turn, 4096).to_owned();
        if finished {
            self.commit();
            self.turn.clear();
        }
    }

    pub(super) fn text(&self) -> &str {
        if self.pending.trim().is_empty() {
            &self.last
        } else {
            self.pending.trim()
        }
    }
}

use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct DisplayState {
    enabled: bool,
    live: bool,
    buffer: CaptionText,
    last: Option<Instant>,
}

impl DisplayState {
    pub(super) fn open() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }

    pub(super) fn set_live(&mut self, live: bool) -> bool {
        if !self.enabled {
            return false;
        }
        self.live = live;
        if live {
            false
        } else {
            self.reset()
        }
    }

    pub(super) fn reset(&mut self) -> bool {
        self.buffer = CaptionText::default();
        self.last = None;
        self.enabled
    }

    pub(super) fn hide(&mut self) -> bool {
        self.enabled = false;
        self.live = false;
        self.reset();
        true
    }

    pub(super) fn caption(
        &mut self,
        source: bool,
        turn_end: bool,
        text: &str,
        finished: bool,
        offset_ms: Option<u32>,
        now: Instant,
    ) -> bool {
        if !self.enabled || !self.live || (source && !turn_end) {
            return false;
        }
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) >= Duration::from_secs(7))
        {
            self.reset();
        }
        self.buffer.push(
            if turn_end { "" } else { text },
            finished || turn_end,
            offset_ms,
        );
        self.last = Some(now);
        true
    }

    pub(super) fn text(&self) -> &str {
        if self.enabled && self.live {
            self.buffer.text()
        } else {
            ""
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_visibility_clears_on_reconnect_stop_and_expiry() {
        let now = Instant::now();
        let mut state = DisplayState::open();
        assert!(!state.caption(false, false, "before Live", false, None, now));
        state.set_live(true);
        assert!(!state.caption(true, false, "source only", false, None, now));
        assert!(state.caption(false, false, "one", false, None, now));
        assert_eq!(state.text(), "one");
        state.set_live(false);
        assert_eq!(state.text(), "");
        state.set_live(true);
        state.caption(false, false, "two", false, None, now);
        state.caption(
            false,
            false,
            "three",
            false,
            None,
            now + Duration::from_secs(8),
        );
        assert_eq!(state.text(), "three");
        assert!(state.reset());
        assert_eq!(state.text(), "");
        state.hide();
        state.set_live(true);
        assert!(!state.caption(false, false, "late", false, None, now));
        assert_eq!(state.text(), "");
    }

    #[test]
    fn combines_deltas_snapshots_and_completed_turns() {
        let mut state = CaptionText::default();
        state.push("Xin", false, Some(0));
        state.push("Xin chào", true, Some(500));
        assert_eq!(state.text(), "Xin chào");
        state.push("Một", false, Some(1000));
        state.push(" câu", false, Some(1100));
        state.push("", true, Some(1200));
        assert_eq!(state.text(), "Một câu");
    }

    #[test]
    fn timeline_split_keeps_snapshot_prefix() {
        let mut state = CaptionText::default();
        state.push("Một câu.", false, Some(0));
        state.push("Một câu. Câu hai", false, Some(5500));
        state.push("Một câu. Câu hai tiếp", false, Some(5600));
        assert_eq!(state.text(), "Câu hai tiếp");
    }

    #[test]
    fn display_and_turn_are_bounded_at_unicode_boundaries() {
        let mut state = CaptionText::default();
        state.push(&"😀".repeat(5000), false, Some(0));
        assert_eq!(state.turn.chars().count(), 4096);
        assert_eq!(state.text(), "😀".repeat(240));
        state = CaptionText::default();
        assert_eq!(state.text(), "");
    }
}
