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
    library::{App, Backend},
};
use alloc::{format, string::String, vec::Vec};
use core::num::NonZeroU64;
use embedded_io_async::{Read, Write};
use nanofish::{
    BodyLength, BodyReader, HttpHeader, HttpMethod as Method, HttpRequest, ResponseWriter,
    StatusCode as Status, StreamingHandler,
};
use omnipotent_format::DocumentId;

struct Response {
    mime: &'static str,
    gzip: bool,
    status: Status,
    bytes: Vec<u8>,
}
fn response<T: serde::Serialize>(code: u16, data: T) -> Result<Response> {
    Ok(Response {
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
            if part.is_empty() || part.len() > 64 {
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
        => $code:literal $output:ty $([$binary:ident])? $(, $alt_code:literal $alt:ty)? |$app:ident| $run:expr; )*) => {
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
            fn dispatch<B:Backend>(self, app:&mut App<'_,B>, args:[&str;5], body:&[u8]) -> Result<Response> {
                match self { $($(#[$attr])* Self::$name => {
                    let $app = app;
                    $(let mut values = args.into_iter();
                    $(let $param = values.next().ok_or(Error::NotFound)?.parse::<$ty>().map_err(|_|Error::NotFound)?;)+)?
                    $(let $data:$input = serde_json::from_slice(body).map_err(|_|Error::Invalid)?;)?
                    routes!(@reply $run, $code, $output $([$binary])? $(, $alt_code, $alt)?)
                },)* }
            }
            #[cfg(feature="contract-tests")]
            fn validate(self, response:&Response) {
                let (verb,path) = match self { $($(#[$attr])* Self::$name => (stringify!($verb),$path),)* };
                crate::schema::validate(verb,path,response.status.as_u16(),response.mime,&response.bytes);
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
                $(routes!(@media op, $code, $binary);)?
                if params != serde_json::json!([]) { op["parameters"] = params; }
                $(op["requestBody"] = serde_json::json!({"required":true,"content":{"application/json":{"schema":$data}}});)?
            })*
            doc.finish()
        }
    };
    (@schema $doc:ident, $out:ty) => {$doc.outputs.subschema_for::<$out>()};
    (@schema $doc:ident, $out:ty [tile]) => {schemars::json_schema!({"type":"string","format":"binary"})};
    (@media $op:ident, $code:literal, tile) => {{
        let content=&mut $op["responses"][stringify!($code)]["content"];
        let schema=content.as_object_mut().unwrap().remove("application/json").unwrap();
        content[crate::maps::WEBP]=schema.clone();
        content[crate::maps::MIME]=schema;
    }};
    (@body) => {false};
    (@body $t:ty) => {true};
    (@reply $run:expr,$code:literal,$output:ty [tile]) => {{
        let tile:$output = $run?;
        Ok(Response {status:$code.into(), bytes:tile.bytes,mime:tile.mime,gzip:tile.gzip})
    }};
    (@reply $run:expr,$code:literal,$output:ty) => {response::<$output>($code, $run?)};
    (@reply $run:expr,$code:literal,$output:ty,$alt_code:literal,$alt:ty) => {match $run? {
        Download::Current(v)=>response::<$output>($code,v), Download::Queued(v)=>response::<$alt>($alt_code,v),
    }};
}

routes! {
    Maps GET "/maps" => 200 Vec<MapArchive> |a| a.maps();
    Tile GET "/tiles/{collection}/{generation}/{z}/{x}/{y}" [collection:String,generation:NonZeroU64,z:u8,x:u32,y:u32]
        => 200 crate::maps::Tile [tile] |a| a.tile(&collection,generation.get(),z,x,y);
    Bootstrap GET "/bootstrap" => 200 Bootstrap |a| a.bootstrap();
    Preview GET "/preview" => 200 Capabilities |a| Ok(a.backend.metadata());
    Status GET "/status" => 200 DeviceStatus |a| Ok(a.backend.status());
    Library GET "/library" => 200 LibraryState |a| a.backend.catalog(None);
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
            } else if (payload && !matches!(req.content_length(), Some(1..=2048)))
                || (!payload && req.content_length().unwrap_or(0) != 0)
            {
                Err(Error::Invalid)
            } else {
                let bytes = if payload { body.all(out).await? } else { &[] };
                route.dispatch(self, args, bytes)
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
        let headers = [
            HttpHeader::content_type(response.mime),
            HttpHeader::new("Cache-Control", "no-store"),
            HttpHeader::new("Content-Encoding", "gzip"),
        ];
        out.send_head(
            response.status,
            &headers[..if response.gzip { 3 } else { 2 }],
            BodyLength::Known(response.bytes.len()),
        )
        .await?;
        for chunk in response.bytes.chunks(8192) {
            out.write(chunk).await?;
        }
        Ok(())
    }
}
