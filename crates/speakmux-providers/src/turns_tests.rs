//! How long the words that must still come may take.

use super::*;

#[tokio::test(start_paused = true)]
async fn a_provider_is_given_its_own_time_for_words_that_must_come() {
    let long = Duration::from_secs(10);
    for (mut turns, expected) in [
        (Turns::new(None, false), EXPECTED),
        (Turns::new(None, false).expecting(long), long),
    ] {
        turns.end();
        assert_eq!(turns.quiet_at(), Some(Instant::now() + QUIET));
        turns.begun();
        assert_eq!(turns.quiet_at(), Some(Instant::now() + expected));
        turns.settled("late", None);
        turns.uttered();
        assert_eq!(turns.quiet_at(), None);
        assert!(matches!(turns.next(), Some(LiveEvent::Settled { .. })));
        assert!(matches!(
            turns.next(),
            Some(LiveEvent::Phrase(phrase)) if phrase.text == "late" && phrase.committed
        ));
    }
}
