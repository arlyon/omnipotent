//! Single route table for the Nanofish dispatcher and host-only OpenAPI exporter.
#[cfg(feature = "device")]
use crate::device::{
    Bundles, Current, Download, Job, Policy, Preferences, Queued, Registered, Saved, Source,
    Storage,
};
use crate::{
    Error, Result,
    api::*,
    catalog::{Action, LibraryState},
    library::{App, Backend, models::ModelRequest},
};
use alloc::{format, string::String, vec::Vec};
use core::num::NonZeroU64;
use embedded_io_async::{Read, Write};
use nanofish::{
    BodyLength, BodyReader, HttpHeader, HttpMethod as Method, HttpRequest, ResponseWriter,
    StatusCode as Status, StreamingHandler,
};
use omnipotent_format::DocumentId;

pub struct Prepared(Response);
enum Response {
    Buffered {
        mime: &'static str,
        gzip: bool,
        status: Status,
        bytes: Vec<u8>,
    },
    Model(ModelRequest),
    Object(String, Option<String>),
}
fn response<T: serde::Serialize>(code: u16, data: T) -> Result<Response> {
    Ok(Response::Buffered {
        mime: "application/json",
        gzip: false,
        status: code.into(),
        bytes: serde_json::to_vec(&data).map_err(|_| Error::Integrity)?,
    })
}
fn failure(error: Error) -> Result<Response> {
    let status = match error {
        Error::NotFound => 404,
        Error::Conflict | Error::Rollback => 409,
        Error::Space => 507,
        Error::TooLarge => 413,
        Error::Io | Error::Integrity => 500,
        Error::Unsupported => 503,
        Error::Signature => 403,
        _ => 400,
    };
    response(
        status,
        ApiError {
            error: format!("{error:?}"),
        },
    )
}

fn captures<'a>(pattern: &str, path: &'a str) -> Option<[&'a str; 5]> {
    let mut args = [""; 5];
    let mut vals = args.iter_mut();
    let mut parts = path.split('/');
    for segment in pattern.split('/') {
        let part = parts.next()?;
        if segment.starts_with('{') {
            // Match a SHA-256 page name with its literal JSON suffix. Keep
            // the existing path-segment budget for the digest and all IDs.
            if part.is_empty() || part.strip_suffix(".json").unwrap_or(part).len() > 64 {
                return None;
            }
            *vals.next()? = part;
        } else if part != segment {
            return None;
        }
    }
    parts.next().is_none().then_some(args)
}

// Request decoding and the response serializer are monomorphized for each route.
// Placeholder types are also the types used to parse path segments.
macro_rules! routes {
    ($($(#[$attr:meta])* $name:ident $verb:ident $path:literal
        $( [$($param:ident:$ty:ty),+] )? $(($data:ident:$input:ty))?
        => $code:literal $output:ty $([$binary:ident])? $(, $alt_code:literal $alt:ty)? |$app:ident $(,$range:ident)?| $run:expr; )*) => {
        #[derive(Clone,Copy)]
        enum Route { $($(#[$attr])* $name,)* }
        impl Route {
            fn find(method: Method, path: &str) -> Option<(Self, [&str;5])> {
                $($(#[$attr])* if method == Method::$verb && let Some(args) = captures($path,path) {
                    return Some((Self::$name,args));
                })*
                None
            }
            fn payload(self) -> bool {
                match self { $($(#[$attr])* Self::$name => routes!(@body $($input)?),)* }
            }
            fn dispatch<B:Backend>(self, app:&mut App<'_,B>, args:[&str;5], body:&[u8], range:Option<&str>) -> Result<Response> {
                match self { $($(#[$attr])* Self::$name => {
                    let $app = app;
                    $(let $range = range;)?
                    $(let mut values = args.into_iter();
                    $(let $param = values.next().ok_or(Error::NotFound)?.parse::<$ty>().map_err(|_|Error::NotFound)?;)+)?
                    routes!(@decode body, [$($data:$input)?] $([$binary])?);
                    routes!(@reply $run, $code, $output $([$binary])? $(, $alt_code, $alt)?)
                },)* }
            }
            #[cfg(feature="contract-tests")]
            fn validate(self, response:&Response) {
                let (verb,path) = match self { $($(#[$attr])* Self::$name => (stringify!($verb),$path),)* };
                if let Response::Buffered { status, mime, bytes, .. } = response {
                    crate::schema::validate(verb,path,status.as_u16(),mime,bytes);
                }
            }
        }
        #[cfg(feature="schema")]
        pub fn openapi() -> serde_json::Value {
            let mut doc = crate::schema::Document::new();
            $($(#[$attr])* {
                let success = [($code,routes!(@schema doc, $output $([$binary])?)) $(,($alt_code,doc.outputs.subschema_for::<$alt>()))?];
                let params = crate::schema::parameters($path,alloc::vec![$($(doc.inputs.subschema_for::<$ty>()),+)?]);
                $(let $data = doc.inputs.subschema_for::<$input>();)?
                let op = doc.operation(stringify!($verb), $path, stringify!($name), &success);
                if params != serde_json::json!([]) { op["parameters"] = params; }
                $(routes!(@media op, $code, $binary);)?
                $(op["requestBody"] = serde_json::json!({"required":true,"content":{"application/json":{"schema":$data}}});)?
            })*
            doc.finish()
        }
    };
    (@decode $body:ident, [$data:ident:$input:ty] [mcp]) => {let $data = $body;};
    (@decode $body:ident, [$data:ident:$input:ty]) => {let $data:$input = serde_json::from_slice($body).map_err(|_|Error::Invalid)?;};
    (@decode $body:ident, [] $([$binary:ident])?) => {};
    (@schema $doc:ident, $out:ty) => {$doc.outputs.subschema_for::<$out>()};
    (@schema $doc:ident, $out:ty [mcp]) => {schemars::json_schema!({"type":"object"})};
    (@media $op:ident, $code:literal, mcp) => {{
        $op["responses"]["202"] = serde_json::json!({"description":"Notification accepted; empty body"});
    }};
    (@reply $run:expr,$code:literal,$output:ty [mcp]) => {{
        match $run {
            Some(value) => response($code, value),
            None => Ok(Response::Buffered { status:202.into(), bytes:Vec::new(), mime:"application/json", gzip:false }),
        }
    }};
    (@schema $doc:ident, $out:ty [registry]) => {schemars::json_schema!({})};
    (@media $op:ident,$code:literal,registry) => {};
    (@reply $run:expr,$code:literal,$output:ty [registry]) => {{
        Ok(Response::Buffered{status:$code.into(),bytes:$run?,mime:"application/json",gzip:false})
    }};
    (@schema $doc:ident, $out:ty [object]) => {routes!(@schema $doc,$out [model])};
    (@media $op:ident,$code:literal,object) => {routes!(@media $op,$code,model)};
    (@reply $run:expr,$code:literal,$output:ty [object]) => {{Ok($run)}};
    (@schema $doc:ident, $out:ty [model]) => {schemars::json_schema!({"type":"string","format":"binary"})};
    (@schema $doc:ident, $out:ty [tile]) => {schemars::json_schema!({"type":"string","format":"binary"})};
    (@media $op:ident, $code:literal, tile) => {{
        let content=&mut $op["responses"][stringify!($code)]["content"];
        let schema=content.as_object_mut().unwrap().remove("application/json").unwrap();
        content[crate::maps::WEBP]=schema.clone();
        content[crate::maps::MIME]=schema;
    }};
    (@media $op:ident, $code:literal, model) => {{
        let content=&mut $op["responses"][stringify!($code)]["content"];
        let schema=content.as_object_mut().unwrap().remove("application/json").unwrap();
        content["application/octet-stream"]=schema;
        $op["parameters"].as_array_mut().unwrap().push(serde_json::json!({"in":"header","name":"Range","required":false,"schema":{"type":"string"},"description":"Optional single byte range, including open-ended and suffix ranges."}));
        $op["responses"]["206"]=$op["responses"]["200"].clone();
        $op["responses"]["404"]=$op["responses"]["default"].clone();
        $op["responses"]["416"]=serde_json::json!({"description":"Unsatisfiable byte range; empty body"});
        for code in ["206", "416"] {
            $op["responses"][code]["headers"]["Content-Range"] = serde_json::json!({"required":true,"schema":{"type":"string"}});
        }
    }};
    (@reply $run:expr,$code:literal,$output:ty [model]) => {{
        Ok(Response::Model($run))
    }};
    (@body) => {false};
    (@body $t:ty) => {true};
    (@reply $run:expr,$code:literal,$output:ty [tile]) => {{
        let tile:$output = $run?;
        Ok(Response::Buffered {status:$code.into(), bytes:tile.bytes,mime:tile.mime,gzip:tile.gzip})
    }};
    (@reply $run:expr,$code:literal,$output:ty) => {response::<$output>($code, $run?)};
    (@reply $run:expr,$code:literal,$output:ty,$alt_code:literal,$alt:ty) => {match $run? {
        Download::Current(v)=>response::<$output>($code,v), Download::Queued(v)=>response::<$alt>($alt_code,v),
    }};
}

routes! {
    Registry GET "/index.json" => 200 Vec<u8> [registry] |a| a.backend.registry(None);
    RegistryPage GET "/pages/{file}" [file:String] => 200 Vec<u8> [registry] |a| {
        let digest=file.strip_suffix(".json").ok_or(Error::NotFound)?;
        crate::decode::<32>(digest).map_err(|_|Error::NotFound)?;
        a.backend.registry(Some(digest))
    };
    Object GET "/objects/sha256/{prefix}/{digest}" [prefix:String,digest:String] => 200 Vec<u8> [object] |_a,range| {
        crate::decode::<32>(&digest).map_err(|_|Error::NotFound)?;
        if digest.get(..2)!=Some(prefix.as_str()){return Err(Error::NotFound)}
        Response::Object(digest,range.map(String::from))
    };
    Mcp POST "/mcp" (data: serde_json::Value) => 200 serde_json::Value [mcp] |a| crate::mcp::handle(a,data);
    Models GET "/models" => 200 Vec<ModelArchive> |a| a.models();
    Model GET "/models/{collection}/{generation}/{id}" [collection:String,generation:NonZeroU64,id:u32]
        => 200 ModelRequest [model] |_a,range| ModelRequest { collection, generation:generation.get(), id, range:range.map(String::from) };
    Maps GET "/maps" => 200 Vec<MapArchive> |a| a.maps();
    Tile GET "/tiles/{collection}/{generation}/{z}/{x}/{y}" [collection:String,generation:NonZeroU64,z:u8,x:u32,y:u32]
        => 200 crate::maps::Tile [tile] |a| a.tile(&collection,generation.get(),z,x,y);
    Bootstrap GET "/bootstrap" => 200 Bootstrap |a| a.bootstrap();
    Preview GET "/preview" => 200 Capabilities |a| Ok(a.backend.metadata());
    Status GET "/status" => 200 DeviceStatus |a| Ok(a.backend.status());
    Library GET "/library" => 200 LibraryState |a| a.backend.catalog(None);
    Page GET "/library/pages/{position}" [position:usize] => 200 LibraryState |a| a.backend.catalog_page(position);
    Plan POST "/library/plan" (members: Vec<crate::discovery::Member>) => 200 crate::selection::Plan |a| a.backend.selection(&members)?.plan(members);
    Discover POST "/library/search" (filter: crate::selection::Filter) => 200 Vec<crate::discovery::Member> |a| Ok::<_,Error>(a.backend.discover(filter)?.available.into_iter().map(|o|crate::discovery::Member{publisher:o.publisher,id:o.release.id}).collect());
    ExportPack POST "/library/pack" (pack: crate::discovery::PersonalPack) => 200 String |_a| pack.export();
    Usage GET "/library/usage" => 200 LibraryUsage |a| a.usage();
    Update POST "/library" (action: Action) => 200 LibraryState |a| a.backend.catalog(Some(action));
    Search POST "/search" (query: SearchQuery) => 200 SearchResults |a| a.search(query);
    Article GET "/resources/{collection}/{generation}/{id}" [collection:String, generation:NonZeroU64, id:u32]
        => 200 ArticleResponse |a| {
            if !crate::valid_id(&collection) { return Err(Error::NotFound); }
            a.article(&collection,generation.get(),DocumentId(id))?.ok_or(Error::NotFound)
        };
    #[cfg(feature="device")] Storage GET "/storage" => 200 Storage |a| a.backend.management()?.storage();
    #[cfg(feature="device")] Jobs GET "/jobs" => 200 Vec<Job> |a| a.backend.management()?.jobs();
    #[cfg(feature="device")] Cancel DELETE "/jobs/{id}" [id:u64] => 202 Queued |a| a.backend.management()?.cancel_job(id);
    #[cfg(feature="device")] Bundles GET "/bundles" => 200 Bundles |a| a.backend.management()?.bundles(None);
    #[cfg(feature="device")] Bundle GET "/bundles/{id}" [id:String] => 200 Bundles |a| a.backend.management()?.bundles(Some(&id));
    #[cfg(feature="device")] Remove DELETE "/bundles/{id}" [id:String] => 200 Saved |a| a.backend.management()?.remove_bundle(&id);
    #[cfg(feature="device")] Download POST "/bundles/{id}/download" [id:String] => 200 Current, 202 Queued |a| a.backend.management()?.request_download(&id);
    #[cfg(feature="device")] Indexes GET "/indexes" => 200 Vec<Source> |a| a.backend.management()?.indexes();
    #[cfg(feature="device")] Register POST "/indexes" (source:Source) => 201 Registered |a| a.backend.management()?.register(source);
    #[cfg(feature="device")] Forget DELETE "/indexes/{id}" [id:String] => 200 Saved |a| a.backend.management()?.forget(&id);
    #[cfg(feature="device")] Refresh POST "/indexes/{id}/refresh" [id:String] => 202 Queued |a| a.backend.management()?.refresh_index(&id);
    #[cfg(feature="device")] Subscriptions GET "/subscriptions" => 200 Vec<Policy> |a| a.backend.management()?.subscriptions();
    #[cfg(feature="device")] Subscribe PUT "/subscriptions/{id}" [id:String] (prefs:Preferences) => 200 Saved |a| a.backend.management()?.subscribe(&id,prefs);
    #[cfg(feature="device")] Unsubscribe DELETE "/subscriptions/{id}" [id:String] => 200 Saved |a| a.backend.management()?.unsubscribe(&id);
}

impl<B: Backend> StreamingHandler for App<'_, B> {
    async fn handle<S: Read + Write, const N: usize>(
        &mut self,
        req: &HttpRequest<'_>,
        body: &mut BodyReader<'_>,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> core::result::Result<(), nanofish::Error> {
        self.prepare(req, body, out)
            .await?
            .send(&self.backend, out)
            .await
    }
}

impl<B: Backend> App<'_, B> {
    /// Resolve the request under the workspace lock, then release it before network writes.
    pub async fn prepare<S: Read + Write, const N: usize>(
        &mut self,
        req: &HttpRequest<'_>,
        body: &mut BodyReader<'_>,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> core::result::Result<Prepared, nanofish::Error> {
        self.backend.poll();
        let matched = Route::find(req.method, req.route_path());
        let result = if let Some((route, args)) = matched {
            let payload = route.payload();
            if payload
                && req.header("Content-Type").is_none_or(|v| {
                    !v.split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .eq_ignore_ascii_case("application/json")
                })
            {
                response(
                    415,
                    ApiError {
                        error: "Expected application/json".into(),
                    },
                )
            } else if (payload && !matches!(req.content_length(), Some(1..)))
                || (!payload && req.content_length().unwrap_or(0) != 0)
            {
                Err(Error::Invalid)
            } else {
                // A selection can span many input chunks. It is one decoded
                // membership record, so enforce the format's allocation budget
                // before buffering it. Ordinary control messages, including the
                // stateless MCP endpoint, use the original 2 KiB wire contract:
                // they must fit nanofish's smallest deployed input workspace
                // together with the HTTP headers, without a second allocation.
                let mut record = Vec::new();
                let bytes = if !payload {
                    &[][..]
                } else if matches!(route, Route::Plan | Route::ExportPack | Route::Update) {
                    let n = req.content_length().unwrap();
                    if n > omnipotent_format::package::MAX_RECORD_BYTES
                        || record.try_reserve_exact(n).is_err()
                    {
                        return Ok(Prepared(failure(Error::TooLarge).map_err(|_| {
                            nanofish::Error::InvalidRequest("JSON encoding failed")
                        })?));
                    }
                    while let Some(part) = body.chunk(out).await? {
                        record.extend_from_slice(part);
                    }
                    record.as_slice()
                } else if req.content_length().unwrap() > 2048 {
                    return Ok(Prepared(failure(Error::Invalid).map_err(|_| {
                        nanofish::Error::InvalidRequest("JSON encoding failed")
                    })?));
                } else {
                    body.all(out).await?
                };
                let mut ranges = req
                    .headers
                    .iter()
                    .filter(|h| h.name.eq_ignore_ascii_case("Range"));
                let range = ranges.next().map(|h| h.value);
                let range = if ranges.next().is_some() {
                    Some("")
                } else {
                    range
                };
                route.dispatch(self, args, bytes, range)
            }
        } else {
            Err(Error::NotFound)
        };
        let response = result
            .or_else(failure)
            .map_err(|_| nanofish::Error::InvalidRequest("JSON encoding failed"))?;
        #[cfg(feature = "contract-tests")]
        if let Some((route, _)) = matched {
            route.validate(&response);
        }
        Ok(Prepared(response))
    }
}

impl Prepared {
    pub async fn send<B: Backend, S: Read + Write, const N: usize>(
        self,
        backend: &B,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> core::result::Result<(), nanofish::Error> {
        let response = match self.0 {
            Response::Object(digest, range) => match backend.shared_object(&digest) {
                Ok(mount) => {
                    let size = mount.bytes;
                    let stream = crate::library::models::ModelStream::open(
                        mount,
                        alloc::vec![0;8192],
                        0..size,
                        range,
                    )
                    .map_err(|_| nanofish::Error::InvalidRequest("Object size"))?;
                    return stream.send(out).await;
                }
                Err(error) => failure(error)
                    .map_err(|_| nanofish::Error::InvalidRequest("JSON encoding failed"))?,
            },
            Response::Model(request) => match request.open(backend) {
                Ok(stream) => return stream.send(out).await,
                Err(error) => failure(error)
                    .map_err(|_| nanofish::Error::InvalidRequest("JSON encoding failed"))?,
            },
            response => response,
        };
        let Response::Buffered {
            mime,
            gzip,
            status,
            bytes,
        } = response
        else {
            unreachable!()
        };
        let headers = [
            HttpHeader::content_type(mime),
            HttpHeader::new("Cache-Control", "no-store"),
            HttpHeader::new("Content-Encoding", "gzip"),
        ];
        out.send_head(
            status,
            &headers[..2 + usize::from(gzip)],
            BodyLength::Known(bytes.len()),
        )
        .await?;
        for chunk in bytes.chunks(8192) {
            out.write(chunk).await?;
        }
        Ok(())
    }
}
