// Caption mode must not initialize a speaker merely to mute it.
pub fn open_player<T, E>(
    captions_only: bool,
    open: impl FnOnce() -> Result<T, E>,
) -> Result<Option<T>, E> {
    if captions_only {
        Ok(None)
    } else {
        open().map(Some)
    }
}

pub fn is_translated_caption(source: bool, turn_end: bool, text: &str) -> bool {
    !source && !turn_end && !text.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn captions_neither_open_nor_write_playback() {
        let opens = Cell::new(0);
        let writes = Cell::new(0);
        for captions_only in [true, false] {
            let mut player = open_player(captions_only, || {
                opens.set(opens.get() + 1);
                Ok::<_, ()>(())
            })
            .unwrap();
            for _ in 0..3 {
                if let Some(()) = player.as_mut() {
                    writes.set(writes.get() + 1);
                }
            }
            if captions_only {
                assert_eq!((opens.get(), writes.get()), (0, 0));
            }
        }
        assert_eq!((opens.get(), writes.get()), (1, 3));
    }

    #[test]
    fn only_nonempty_translated_text_counts_as_a_caption() {
        assert!(!is_translated_caption(true, false, "Hello"));
        assert!(!is_translated_caption(false, false, " "));
        assert!(!is_translated_caption(false, true, "turn"));
        assert!(is_translated_caption(false, false, "Xin chào"));
    }
}
