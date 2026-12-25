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

/// The provider refused the request. A person reads what to check, and the next
/// prompt gives the model the bare reason.
#[test]
fn a_refusal_names_its_route_and_what_to_check() {
    for (code, parts) in [
        (
            "404-no-host",
            &["price cap", "keeps no data", "parameter"][..],
        ),
        ("404-model", &["no such model", "price cap"]),
        ("404-price", &["price cap"]),
        ("404-data-policy", &["no-data condition"]),
        ("403-guardrail", &["guardrail"]),
        ("402", &["credits"]),
        ("401", &["key"]),
    ] {
        let reason = format!("provider-http-{code}");
        let mut chat = waiting();
        step(&mut chat, charged(1));
        chat.update(Instant::now(), Update::Done(Err(reason.clone())));
        let [.., Message::Error(why), Message::Summary(_)] = &chat.log[..] else {
            panic!("{:?}", chat.log)
        };
        assert!(why.contains("the route code"), "{why}");
        // In the order of the list, the most likely one first.
        let places: Vec<_> = parts.iter().map(|part| why.find(part)).collect();
        assert!(places.is_sorted(), "{why}");
        assert!(why.contains(&reason), "{why}");
        for part in parts {
            assert!(why.contains(part), "{why}");
            // The row of a sub-agent says it too.
            assert!(problem(&reason).contains(part), "{reason}");
        }
        let told = &chat.ui.screen().unwrap().previous[0].answer;
        assert!(told.contains(&format!("Error: {reason}. ")), "{told}");
        assert!(!told.contains("Check"), "{told}");
    }
}

/// The text is the answer of its prompt, and the line below it tells how to get
/// the rest. The model reads the text alone.
#[test]
fn an_answer_that_was_cut_off_says_so() {
    let half = "The first half";
    let mut chat = waiting();
    step(&mut chat, Progress::Delta(half.into()));
    step(&mut chat, charged(1));
    step(&mut chat, Progress::Cut(8192));
    chat.update(Instant::now(), Update::Done(Ok(half.into())));
    let [
        ..,
        Message::Agent(text),
        Message::Note(line),
        Message::Summary(_),
    ] = &chat.log[..]
    else {
        panic!("{:?}", chat.log)
    };
    assert_eq!(text, half);
    assert!(
        line.contains("cut off at the limit of 8192 tokens"),
        "{line}"
    );
    assert!(line.contains("Send \"continue\""), "{line}");
    assert_eq!(chat.ui.screen().unwrap().previous[0].answer, half);
    chat.ui.insert("continue").unwrap();
    chat.ui.enter().unwrap();
    chat.update(Instant::now(), Update::Done(Ok("The rest".into())));
    let [.., Message::Agent(_), Message::Summary(_)] = &chat.log[..] else {
        panic!("{:?}", chat.log)
    };
}

/// The time of the prompt is over, and with it that of an open question.
#[test]
fn a_prompt_without_time_names_its_limit() {
    for error in ["expired", "approval-timeout"] {
        let mut chat = waiting();
        step(&mut chat, charged(3));
        chat.update(Instant::now(), Update::Done(Err(error.into())));
        let [.., Message::Note(end), Message::Summary(_)] = &chat.log[..] else {
            panic!("{:?}", chat.log)
        };
        assert!(end.starts_with("Stopped at a limit · "), "{end}");
        assert!(end.contains("used all its time, 1.0s"), "{end}");
        // A script still finds the reason.
        assert_eq!(reported(end, error), format!("{end} ({error})"));
    }
}
