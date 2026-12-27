//! Stateless, read-only MCP. Tool execution shares the library's validated read paths.
use crate::{
    Error,
    api::SearchQuery,
    library::{App, Backend},
};
use alloc::{format, string::String};
use omnipotent_format::DocumentId;
use serde::Deserialize;
use serde_json::{Value, json};

pub(crate) const PROTOCOL: &str = "2025-06-18";

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn result(id: Value, value: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":value})
}

fn tools() -> Value {
    json!({"tools":[
        {"name":"search_library","description":"Search installed articles using a quantized embedding.",
         "inputSchema":{"type":"object","properties":{"embedding":{"type":"array","minItems":256,"maxItems":256,"items":{"type":"integer","minimum":-127,"maximum":127},"contains":{"not":{"const":0}}}},"required":["embedding"],"additionalProperties":false},
         "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}},
        {"name":"read_article","description":"Read an article from an installed collection generation.",
         "inputSchema":{"type":"object","properties":{"collection":{"type":"string","minLength":1,"maxLength":64,"pattern":"^[a-z][a-z0-9-]*$"},"generation":{"type":"integer","minimum":1,"maximum":18446744073709551615u64},"id":{"type":"integer","minimum":0,"maximum":4294967295u64}},"required":["collection","generation","id"],"additionalProperties":false},
         "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}}
    ]})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    name: String,
    arguments: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Article {
    collection: String,
    generation: u64,
    id: u32,
}

// None means an accepted notification: HTTP 202 with no JSON-RPC response.
pub(crate) fn handle<B: Backend>(app: &mut App<'_, B>, bytes: &[u8]) -> Option<Value> {
    let request: Value = match serde_json::from_slice(bytes) {
        Ok(value) => value,
        Err(_) => return Some(error(Value::Null, -32700, "Parse error")),
    };
    let id = request.get("id").cloned();
    let valid_id = id
        .as_ref()
        .is_none_or(|id| id.is_string() || id.as_i64().is_some() || id.as_u64().is_some());
    let valid = request.as_object().is_some_and(|object| {
        object
            .keys()
            .all(|key| matches!(key.as_str(), "jsonrpc" | "id" | "method" | "params"))
    }) && request["jsonrpc"] == "2.0"
        && request["method"].is_string()
        && valid_id
        && request.get("params").is_none_or(Value::is_object);
    if !valid {
        return Some(error(
            if valid_id {
                id.unwrap_or(Value::Null)
            } else {
                Value::Null
            },
            -32600,
            "Invalid Request",
        ));
    }
    let method = request["method"].as_str().unwrap();
    let params = request.get("params");
    let Some(id) = id else {
        // Notifications never execute tools or any other backend operation.
        return None;
    };
    let value = match method {
        "initialize" => {
            let Some(params) = params else {
                return Some(error(id, -32602, "Invalid params"));
            };
            if !params["protocolVersion"].is_string()
                || !params["capabilities"].is_object()
                || !params["clientInfo"]["name"].is_string()
                || !params["clientInfo"]["version"].is_string()
            {
                return Some(error(id, -32602, "Invalid params"));
            }
            json!({"protocolVersion":PROTOCOL,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"omnipotent","version":env!("CARGO_PKG_VERSION")}})
        }
        "tools/list" => {
            if params.is_some_and(|p| !p.as_object().unwrap().is_empty()) {
                return Some(error(id, -32602, "Invalid params"));
            }
            tools()
        }
        "tools/call" => {
            let call: Call = match params.cloned().and_then(|p| serde_json::from_value(p).ok()) {
                Some(call) => call,
                None => return Some(error(id, -32602, "Invalid params")),
            };
            let data = match call.name.as_str() {
                "search_library" => {
                    let query: SearchQuery =
                        match serde_json::from_value::<SearchQuery>(call.arguments) {
                            Ok(query)
                                if query.embedding.len() == 256
                                    && !query.embedding.contains(&i8::MIN)
                                    && query.embedding.iter().any(|&v| v != 0) =>
                            {
                                query
                            }
                            _ => return Some(error(id, -32602, "Invalid embedding")),
                        };
                    app.search(query)
                        .and_then(|v| serde_json::to_value(v).map_err(|_| Error::Integrity))
                }
                "read_article" => {
                    let article: Article = match serde_json::from_value::<Article>(call.arguments) {
                        Ok(article)
                            if crate::valid_id(&article.collection) && article.generation != 0 =>
                        {
                            article
                        }
                        _ => return Some(error(id, -32602, "Invalid article locator")),
                    };
                    app.article(
                        &article.collection,
                        article.generation,
                        DocumentId(article.id),
                    )
                    .and_then(|v| v.ok_or(Error::NotFound))
                    .and_then(|v| serde_json::to_value(v).map_err(|_| Error::Integrity))
                }
                _ => return Some(error(id, -32602, "Unknown tool")),
            };
            match data {
                Ok(data) => {
                    json!({"content":[{"type":"text","text":"Library read completed; see structuredContent."}],"structuredContent":data,"isError":false})
                }
                Err(err) => {
                    json!({"content":[{"type":"text","text":format!("Library read failed: {err:?}")}],"isError":true})
                }
            }
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(result(id, value))
}

#[cfg(all(test, feature = "contract-tests"))]
#[test]
fn advertised_tool_input_contracts_match_library_validation() {
    let tools = tools();
    let search = jsonschema::validator_for(&tools["tools"][0]["inputSchema"]).unwrap();
    assert!(search.is_valid(&json!({"embedding":alloc::vec![1;256]})));
    for invalid in [
        json!({"embedding":alloc::vec![0;256]}),
        json!({"embedding":alloc::vec![-128;256]}),
        json!({"embedding":alloc::vec![1;255]}),
        json!({"embedding":alloc::vec![1;256],"extra":true}),
    ] {
        assert!(!search.is_valid(&invalid));
    }
    let article = jsonschema::validator_for(&tools["tools"][1]["inputSchema"]).unwrap();
    assert!(article.is_valid(&json!({"collection":"wikipedia-en","generation":1,"id":0})));
    for invalid in [
        json!({"collection":"1wrong","generation":1,"id":0}),
        json!({"collection":"../file","generation":1,"id":0}),
        json!({"collection":"ok","generation":0,"id":0}),
        json!({"collection":"ok","generation":1,"id":4294967296u64}),
        json!({"collection":"ok","generation":1,"id":0,"extra":true}),
    ] {
        assert!(!article.is_valid(&invalid));
    }
}
