use super::*;
use agents_runtime::native::work::{Field, Kind};
use serde_json::{Value, json};

fn example() -> Config {
    serde_json::from_str(include_str!("../../gateway.openrouter.json")).unwrap()
}

fn routes() -> Config {
    serde_json::from_value(json!({
        "version":1,"routes":[{"alias":"a","model":"thing","upstreams":["x","y"],
            "limit":8192,"context":4096,"output":1024,"prompt_micros_per_million":0,"completion_micros_per_million":0}],
        "upstreams":[{"name":"y","base_url":"http://127.0.0.1:8801/v1","wire":"messages","credential":{"kind":"local"}},
            {"name":"x","base_url":"http://127.0.0.1:8802/v1","wire":"responses","credential":{"kind":"local"}}]
    })).unwrap()
}

#[test]
fn uses_shared_route_order_and_limits() {
    let mut cfg = routes();
    cfg.validate().unwrap();
    assert_eq!(
        cfg.select("a", &[], 4096, 4096).unwrap().1.wire,
        Wire::Responses
    );
    assert_eq!(
        cfg.select("a", &["x".into()], 4096, 4096).unwrap().1.wire,
        Wire::Messages
    );
    assert_eq!(
        cfg.select("a", &["x".into(), "y".into()], 0, 1)
            .err()
            .unwrap(),
        "no-upstream"
    );
    assert_eq!(
        cfg.select("a", &[], 4097, 4096).err().unwrap(),
        "over-limit"
    );
    assert_eq!(
        cfg.select("missing", &[], 0, 1).err().unwrap(),
        "model-unknown"
    );
    cfg.routes[0].upstreams.push("y".into());
    assert_eq!(cfg.validate().unwrap_err(), "duplicate-upstream");
    cfg.routes[0].upstreams[2] = "z".into();
    assert_eq!(cfg.validate().unwrap_err(), "unknown-upstream");
    let mut cfg = routes();
    cfg.routes.push(routes().routes.remove(0));
    assert_eq!(cfg.validate().unwrap_err(), "duplicate-route");
    let mut cfg = routes();
    cfg.upstreams.push(routes().upstreams.remove(0));
    assert_eq!(cfg.validate().unwrap_err(), "duplicate-upstream");
}

#[test]
fn keychain_is_never_sent_to_another_origin() {
    let mut cfg = example();
    cfg.validate().unwrap();
    cfg.upstreams[0].base_url = "https://other.invalid/api/v1".into();
    assert_eq!(
        cfg.validate().unwrap_err(),
        "openrouter-credential-destination"
    );
    let mut cfg = example();
    cfg.routes[0].provider = None;
    assert_eq!(
        cfg.validate().unwrap_err(),
        "openrouter-requires-pinned-provider"
    );
    let mut cfg = example();
    cfg.routes[0].model = "fixture/name:free".into();
    assert_eq!(
        cfg.validate().unwrap_err(),
        "openrouter-requires-fixed-model"
    );
    for url in [
        "http://outside.invalid/v1",
        "http://127.0.0.1@outside.invalid/v1",
        "https://127.0.0.1/v1",
        "http://127.0.0.1/v1?foo",
    ] {
        let mut cfg = routes();
        cfg.upstreams[0].base_url = url.into();
        assert!(cfg.validate().is_err());
    }
}

#[test]
fn final_worker_turn_only_offers_finish() {
    let cfg = example();
    let route = &cfg.routes[0];
    let request = Request {
        version: 1,
        quote: cfg.quote("code").unwrap(),
        previous: vec![],
        instructions: "Review".into(),
        prompt: "Answer".into(),
        fields: vec![Field {
            name: "passed".into(),
            kind: Kind::Flag,
            required: true,
        }],
        tools: vec![],
        history: vec![Exchange {
            call: Call {
                id: "c2".into(),
                action: Action::ListFiles { path: ".".into() },
            },
            result: Observation {
                ok: true,
                output: "file".into(),
            },
        }],
    };
    let data = wire::encode(route, &cfg.upstreams[0], &request).unwrap();
    let sent: Value = serde_json::from_slice(&data).unwrap();
    let tools = sent["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0]["function"]["name"], "finish");
    assert_eq!(sent["provider"]["allow_fallbacks"], false);
    assert_eq!(sent["provider"]["only"], sent["provider"]["order"]);
    assert_eq!(sent["provider"]["zdr"], true);
    assert_eq!(sent["provider"]["data_collection"], "deny");
    assert_eq!(sent["parallel_tool_calls"], false);
    assert_eq!(sent["tool_choice"], "required");
    let text = String::from_utf8(data).unwrap();
    for private in [
        "keychain",
        "service",
        "account",
        "revision",
        "ceiling",
        "alias",
        "credential",
    ] {
        assert!(!text.contains(&format!("\"{private}\"")));
    }
}

#[test]
fn settle_before_rejecting_unsafe_results() {
    let cfg = example();
    let route = &cfg.routes[0];
    let decode =
        |body: &Value| wire::decode(route, &cfg.upstreams[0], &serde_json::to_vec(body).unwrap());
    let function = json!({"id":"c1","type":"function","function":{"name":"finish","arguments":"{\"passed\":true}"}});
    let valid = json!({"provider":route.provider.as_ref().unwrap().name,"model":route.model,
        "usage":{"prompt_tokens":60,"completion_tokens":9,"cost":0.000015},
        "choices":[{"finish_reason":"tool_calls","message":{"role":"assistant","content":null,"tool_calls":[function]}}]});
    assert!(matches!(
        decode(&valid),
        Response::Billed {
            content: Content::Finish { .. },
            ..
        }
    ));
    for (pointer, value) in [
        ("/provider", json!("unrequested")),
        ("/model", json!("another/model")),
        ("/choices/0/finish_reason", json!("length")),
        (
            "/choices/0/message/content",
            json!("and other instructions"),
        ),
        ("/choices/0/message/tool_calls", json!([function, function])),
        (
            "/choices/0/message/tool_calls/0/function/arguments",
            json!("{\"passed\":false,\"passed\":true}"),
        ),
        (
            "/choices/0/message/tool_calls/0/function/name",
            json!("Bash"),
        ),
    ] {
        let mut response = valid.clone();
        *response.pointer_mut(pointer).unwrap() = value;
        assert!(
            matches!(
                decode(&response),
                Response::Billed {
                    content: Content::Invalid,
                    ..
                }
            ),
            "{pointer}"
        );
    }
    let mut response = valid;
    response["usage"]["cost"] = Value::Null;
    assert!(matches!(decode(&response), Response::Uncertain(_)));
    assert_eq!(
        rejection(
            404,
            br#"{"error":{"message":"guardrail against fixture private text"}}"#
        ),
        "provider-http-404-guardrail"
    );
}
