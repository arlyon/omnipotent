//! Host-only OpenAPI 3.1 generation. Never linked by the embedded application.
use crate::api::ApiError;
use alloc::vec::Vec;
use schemars::{
    Schema, SchemaGenerator,
    generate::SchemaSettings,
    transform::{RecursiveTransform, ReplaceConstValue},
};
use serde_json::{Value, json};

// feTS widens `const` to string and infers `unknown` for a type array when
// resolving tagged unions. Use equivalent enum and anyOf representations.
fn nullable(schema: &mut Schema) {
    if let Some(types) = schema.get("type").and_then(|t| t.as_array()) {
        assert!(types.len() == 2 && types.contains(&json!("null")));
        let kind = types
            .iter()
            .find(|v| v.as_str() != Some("null"))
            .unwrap()
            .clone();
        schema.insert("type".into(), kind);
        let value = core::mem::replace(schema, schemars::json_schema!({}));
        *schema = schemars::json_schema!({"anyOf":[value,{"type":"null"}]});
    }
}

// Match the signed, nonzero vector accepted by checked_vector, not all i8 arrays.
pub(crate) fn vector_bounds(schema: &mut Schema) {
    schema.insert(
        "items".into(),
        json!({"type":"integer","minimum":-127,"maximum":127}),
    );
    schema.insert("contains".into(), json!({"not":{"const":0}}));
}

pub(crate) struct Document {
    pub inputs: SchemaGenerator,
    pub outputs: SchemaGenerator,
    paths: Value,
}
impl Document {
    pub fn new() -> Self {
        let mut settings = SchemaSettings::draft2020_12()
            .with_transform(ReplaceConstValue::default())
            .with_transform(RecursiveTransform(nullable));
        settings.definitions_path = "/components/schemas".into();
        Self {
            inputs: settings.clone().into_generator(),
            outputs: settings.for_serialize().into_generator(),
            paths: json!({}),
        }
    }
    pub fn operation(
        &mut self,
        method: &str,
        path: &str,
        name: &str,
        success: &[(u16, Schema)],
    ) -> &mut Value {
        let mut responses = json!({});
        let failure = json!({"description":"Error","content":{"application/json":{"schema":self.outputs.subschema_for::<ApiError>()}}});
        if success.iter().any(|(status, _)| *status == 200) {
            responses["default"] = failure;
        } else {
            // feTS treats a default response as a possible success without a 200 entry.
            for code in [
                "400", "403", "404", "409", "413", "415", "416", "500", "503", "507",
            ] {
                responses[code] = failure.clone();
            }
        }
        for (code, schema) in success {
            responses[alloc::format!("{code}")] =
                json!({"description":"Success","content":{"application/json":{"schema":schema}}});
        }
        let operation = json!({"operationId":name,"responses":responses});
        let verb = method.to_ascii_lowercase();
        assert!(self.paths[path][&verb].is_null());
        let entry = &mut self.paths[path][verb];
        *entry = operation;
        entry
    }
    pub fn finish(mut self) -> Value {
        let mut schemas = self.outputs.take_definitions(true);
        for (name, schema) in self.inputs.take_definitions(true) {
            if let Some(existing) = schemas.get(&name) {
                assert_eq!(existing, &schema, "ambiguous schema {name}");
            }
            schemas.insert(name, schema);
        }
        json!({"openapi":"3.1.0","info":{"title":"Omnipotent library","version":"1"},"paths":self.paths,"components":{"schemas":schemas}})
    }
}

pub(crate) fn parameters(path: &str, types: Vec<Schema>) -> Value {
    let names: Vec<_> = path
        .split('/')
        .filter_map(|p| p.strip_prefix('{')?.strip_suffix('}'))
        .collect();
    assert_eq!(names.len(), types.len(), "parameter mismatch for {path}");
    let params: Vec<_> = names
        .into_iter()
        .zip(types)
        .map(|(name, mut schema)| {
            if schema.get("type") == Some(&json!("string")) {
                schema.insert("minLength".into(), json!(1));
                schema.insert("maxLength".into(), json!(64));
            }
            json!({"in":"path","name":name,"required":true,"schema":schema})
        })
        .collect();
    Value::Array(params)
}

#[cfg(all(test, feature = "contract-tests"))]
#[test]
fn request_contract_rejects_bad_queries_and_incomplete_actions() {
    let spec = crate::api::openapi();
    for (path, valid, invalid) in [
        (
            "/search",
            json!({"embedding":alloc::vec![1;256]}),
            alloc::vec![
                json!({"embedding":alloc::vec![1;255]}),
                json!({"embedding":alloc::vec![0;256]}),
                json!({"embedding":alloc::vec![-128;256]}),
                json!({"embedding":alloc::vec![1;256],"query":"extra"})
            ],
        ),
        (
            "/library",
            json!({"action":"download","id":"world","publisher":"test"}),
            alloc::vec![
                json!({"action":"download","id":"world"}),
                json!({"action":"unknown"})
            ],
        ),
    ] {
        let mut schema = spec["paths"][path]["post"]["requestBody"]["content"]["application/json"]
            ["schema"]
            .clone();
        schema["components"] = spec["components"].clone();
        let validator = jsonschema::validator_for(&schema).unwrap();
        assert!(validator.is_valid(&valid));
        for wrong in invalid {
            assert!(!validator.is_valid(&wrong), "{path} accepted {wrong}");
        }
    }
}

#[cfg(feature = "contract-tests")]
pub(crate) fn validate(method: &str, template: &str, status: u16, mime: &str, bytes: &[u8]) {
    let mut spec = crate::api::openapi();
    let responses = &spec["paths"][template][method.to_ascii_lowercase()]["responses"];
    let key = alloc::format!("{status}");
    let response = responses.get(&key).unwrap_or_else(|| {
        assert!(
            status >= 400,
            "undocumented success {method} {template}: {status}"
        );
        &responses["default"]
    });
    if response.get("content").is_none() {
        assert!(bytes.is_empty(), "unexpected response body");
        return;
    }
    if mime != "application/json" {
        assert_eq!(response["content"][mime]["schema"]["format"], "binary");
        assert!(!bytes.is_empty());
        return;
    }
    let mut schema = response["content"]["application/json"]["schema"].clone();
    assert!(
        schema.is_object(),
        "missing schema: {method} {template} {status}"
    );
    schema["components"] = spec["components"].take();
    let data: Value = serde_json::from_slice(bytes).unwrap();
    if let Err(err) = jsonschema::validate(&schema, &data) {
        panic!(
            "{method} {template} {status} at {}: {err}",
            err.instance_path
        );
    }
}
