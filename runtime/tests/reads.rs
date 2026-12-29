use agents_runtime::reads::{Outcome, Read};

fn rejected<T: std::fmt::Debug>(attempt: agents_runtime::Result<T>) {
    let refusal = attempt.unwrap_err();
    assert_eq!(format!("{refusal:?}"), "Invalid");
    assert_eq!(format!("{refusal}"), "invalid request");
}

#[test]
fn pending_call_selects_reply_type() {
    let issue = Read::decode("issue_status", br#"{"issue":42}"#).unwrap();
    let order = Read::decode("lookup", br#"{"order":9}"#).unwrap();
    assert_eq!(issue, Read::Issue(42));
    assert_eq!(order, Read::Order(9));
    assert_eq!(
        issue.project(br#"{"status":"open"}"#).unwrap(),
        Outcome::Open
    );
    assert_eq!(
        issue.project(br#"{"status":"closed"}"#).unwrap(),
        Outcome::Closed
    );
    assert_eq!(
        order.project(br#"{"status":"shipped"}"#).unwrap(),
        Outcome::Shipped
    );
    assert_eq!(
        order.project(br#"{"status":"pending"}"#).unwrap(),
        Outcome::Pending
    );
    rejected(issue.project(br#"{"status":"shipped"}"#));
    rejected(order.project(br#"{"status":"open"}"#));
    rejected(Read::decode("issue_status", br#"{"order":9}"#));
    rejected(Read::decode("lookup", br#"{"issue":42}"#));
    rejected(Read::decode("issue.create", br#"{"issue":42}"#));
}

#[test]
fn ambiguous_frames_rejected_early() {
    for value in [
        "null",
        "[]",
        "[42]",
        "[\"open\"]",
        "{}",
        "{\"issue\":",
        "{\"issue\":42.0}",
        "{\"issue\":\"42\"}",
        "{\"issue\":42,\"issue\":42}",
        "{\"issue\":42} {}",
        "{\"issue\":42,\"revision\":1}",
        "{\"status\":\"open\",\"call\":\"c1\"}",
        "{\"status\":\"open\",\"status\":\"open\"}",
        "{\"status\":\"open\"} trailing",
        "{\"status\":1}",
        "{\"status\":{\"open\":true}}",
        "{\"status\":{\"open\":null}}",
    ] {
        rejected(Read::decode("issue_status", value.as_bytes()));
        rejected(Read::Issue(42).project(value.as_bytes()));
    }
    let huge = format!("{}{{\"issue\":42}}", " ".repeat(4096));
    rejected(Read::decode("issue_status", huge.as_bytes()));
}

#[test]
fn synthetic_fields_never_leak() {
    for canary in [
        "synthetic/model/reference",
        "synthetic/tool/reference",
        "MODEL_TEST_CANARY_7",
        "TOOL_TEST_CANARY_9",
    ] {
        rejected(Read::decode(canary, br#"{"issue":42}"#));
        let bad = format!(r#"{{"issue":42,"binding":"{canary}"}}"#);
        rejected(Read::decode("issue_status", bad.as_bytes()));
        let bad = format!(r#"{{"order":9,"token":"{canary}"}}"#);
        rejected(Read::decode("lookup", bad.as_bytes()));
        for (read, status) in [(Read::Issue(42), "open"), (Read::Order(9), "shipped")] {
            let bad = format!(r#"{{"status":"{status}","body":"{canary}"}}"#);
            rejected(read.project(bad.as_bytes()));
            let bad = format!(r#"{{"status":"{canary}"}}"#);
            rejected(read.project(bad.as_bytes()));
        }
    }
}
