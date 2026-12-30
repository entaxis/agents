//! Linux I/O for the native SDK. Only the gateway binary has an upstream client.
pub mod audio;
pub mod batch;
pub mod bus;
pub mod context;
pub mod delegate;
pub mod drive;
mod engine;
mod failure;
pub mod limits;
mod local;
pub mod mcp;
pub mod os;
pub mod paths;
pub mod policy;
pub mod protocol;
pub mod repl;
pub mod sandbox;
pub mod settings;
mod stream;
pub mod surf;
#[cfg(test)]
mod tests;
pub mod trace;
pub mod vendor;
#[cfg(test)]
mod walls;
pub mod work;
pub mod work_items;

pub use engine::{Progress, Run, Usage};
pub use failure::{REPLY, SILENCE, failure, refusal};
pub use local::{Socket, connect, default_socket, listen, peer, read_frame, write_frame};
pub use protocol::RouteInfo;
pub use stream::{RelayReply, Report, relay, report, routes};
pub type Result<T> = std::result::Result<T, String>;

// Each generated library owns its value type. Bind all three through the
// same stable value constructors. No provider JSON enters the model.
macro_rules! binding {
    ($module:ident, $model:ident, $val:ident) => {
        pub mod $module {
            pub use $model::*;
            pub type Val = $model::$val;
            pub fn key(s: &str) -> Str_ {
                s.as_bytes().to_vec().into()
            }
            #[allow(non_snake_case)]
            pub fn ValBool(b: bool) -> Val {
                Val {
                    kind: key("bool"),
                    b,
                    ..Val::default()
                }
            }
            pub fn text(s: &str) -> Val {
                Val {
                    kind: key("text"),
                    s: key(s),
                    ..Val::default()
                }
            }
            pub fn member(ty: &str, name: &str) -> Val {
                Val {
                    kind: key("member"),
                    s: key(&format!("{ty}.{name}")),
                    ..Val::default()
                }
            }
            pub fn none() -> Val {
                Val {
                    kind: key("null"),
                    ..Val::default()
                }
            }
            pub fn record(ty: &str, fields: &[(&str, Val)]) -> Val {
                let (names, values) = fields.iter().map(|(k, v)| (key(k), v.clone())).unzip();
                V2_RecOf(&key(ty), &names, &values)
            }
            pub fn strings(values: &[String]) -> Val {
                V2_ListOf(&values.iter().map(|v| text(v)).collect())
            }
            pub fn args(fields: &[(&str, Val)]) -> Map_<Val> {
                fields.iter().map(|(n, v)| (key(n), v.clone())).collect()
            }
            pub fn decode<T: serde::de::DeserializeOwned>(v: &Val) -> super::Result<T> {
                serde_json::from_slice(&V2_ToJson(v, &Default::default(), true))
                    .map_err(|_| "invalid-model-output".into())
            }
            /// Generated queries put each field of a returned record in
            /// the answer map. Only non-record values use "returns".
            pub fn decode_record<T: serde::de::DeserializeOwned>(
                name: &str,
                fields: Map_<Val>,
            ) -> super::Result<T> {
                let (names, values) = fields.into_iter().unzip();
                decode(&V2_RecOf(&key(name), &names, &values))
            }
            pub fn reason(value: &Str_) -> String {
                if value.is_empty() {
                    return "invalid-model-transition".to_string();
                }
                String::from_utf8_lossy(value).into_owned()
            }
        }
    };
}
binding!(live, live_model, V2_Val);
binding!(worker, work_model, V2_Val);
#[cfg(feature = "gateway")]
binding!(routing, routing_model, V2_Val);

pub fn private_dir(path: &std::path::Path, create: bool) -> Result<std::path::PathBuf> {
    crate::storage::private_directory(path, create).map_err(|_| "private-directory-required".into())
}
