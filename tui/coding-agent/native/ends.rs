//! What a person reads when a turn ends without an answer.
use super::*;

/// A chat that waits for the answer to its first prompt.
fn waiting() -> Chat {
    let mut chat = Chat::new(sample(), "native".into());
    chat.ui.insert("Explain it").unwrap();
    chat.ui.enter().unwrap();
    chat
}

fn step(chat: &mut Chat, progress: Progress) {
    chat.update(Instant::now(), Update::Step(progress));
}

/// The person has read that text and maybe acts on it.
#[test]
fn a_broken_reply_keeps_its_text_and_says_why() {
    let mut chat = waiting();
    let (turn, ceiling) = (1, 5);
    step(&mut chat, Progress::Reserved { turn, ceiling });
    step(&mut chat, Progress::Delta("The first half".into()));
    let broken = Err("interrupted-stream".into());
    chat.update(Instant::now(), Update::Done(broken));
    let [
        ..,
        Message::Agent(text),
        Message::Error(why),
        Message::Summary(_),
    ] = &chat.log[..]
    else {
        panic!("{:?}", chat.log)
    };
    assert!(text.starts_with("The first half"), "{text}");
    assert!(text.contains("broke off"), "{text}");
    assert!(why.contains("the provider broke before"), "{why}");
    assert!(why.contains("charge unknown"), "{why}");
}
