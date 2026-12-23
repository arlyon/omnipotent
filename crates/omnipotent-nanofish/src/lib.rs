//! Mount selected Omnipotent routes in a Nanofish handler with [`try_handle`],
//! or use [`serve_connection`] for a standalone, one-request server.
//!
//! Platforms supply a [`FileStore`] and an `embedded_io_async` stream. A file's
//! declared representation is sent unchanged; neither database records nor a
//! universal content codec are part of this interface. The source must keep
//! each opened representation immutable for the lifetime of the request.
#![no_std]
#![forbid(unsafe_code)]

use embedded_io_async::{Read, Write};
use nanofish::{
    BodyLength, BodyReader, Error, HttpHeader, HttpRequest, ResponseWriter, StatusCode,
    StreamingHandler, handle_http_stream_connection_with_sizes, serve_with,
};
pub use nanofish::{FileStat, FileStore};
pub use omnipotent_core::Route;
use omnipotent_core::{Operation, classify};

pub mod sample;

/// Maximum file bytes read into the serving buffer at once.
pub const STREAM_BUFFER_SIZE: usize = 8192;

/// Only `Unhandled` permits the host to try another handler.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Handled,
    Unhandled,
}

/// Delegate from a Nanofish `StreamingHandler`. The host retains the body
/// reader, authentication, deadlines and connection lifecycle. Match against
/// the raw path (no query, no decoding), in order, before any store access.
/// `Route::mount("/library")` maps `/library/opds` to `/opds` in `files`.
/// An owned miss sends 404; an unowned request leaves the writer untouched.
///
/// # Errors
/// Propagate errors to the server. Never send a fallback response on error:
/// part of the response may already be on the wire.
pub async fn try_handle<W: Write, F: FileStore, const HEAD_SIZE: usize>(
    routes: &[Route<'_>],
    files: &F,
    request: &HttpRequest<'_>,
    response: &mut ResponseWriter<'_, W, HEAD_SIZE>,
) -> Result<Outcome, Error> {
    let Some(Operation::Serve(path)) = classify(routes, request.route_path()) else {
        return Ok(Outcome::Unhandled);
    };
    // Nanofish resolves static files from route_path, not the query. Preserve
    // the original request and its headers for the host.
    let mounted;
    let local = if path == request.route_path() {
        request
    } else {
        mounted = HttpRequest {
            path,
            method: request.method,
            version: request.version,
            headers: request.headers.clone(),
            body: request.body,
        };
        &mounted
    };
    serve_owned(files, local, response).await?;
    Ok(Outcome::Handled)
}

async fn serve_owned<W: Write, F: FileStore, const HEAD_SIZE: usize>(
    files: &F,
    request: &HttpRequest<'_>,
    response: &mut ResponseWriter<'_, W, HEAD_SIZE>,
) -> Result<(), Error> {
    let mut buffer = [0; STREAM_BUFFER_SIZE];
    let extra = [HttpHeader::new("X-Content-Type-Options", "nosniff")];
    if serve_with(files, request, response, &mut buffer, &extra).await? {
        return Ok(());
    }
    let message = b"Not found\n";
    response
        .send_head(
            StatusCode::NotFound,
            &[HttpHeader::content_type("text/plain; charset=utf-8")],
            BodyLength::Known(message.len()),
        )
        .await?;
    response.write(message).await
}

/// Standalone file handler for hosts that supply their own connection driver.
/// For partial route delegation use [`try_handle`] instead.
pub struct Files<'a, F>(pub &'a F);

impl<F: FileStore> StreamingHandler for Files<'_, F> {
    async fn handle<S: Read + Write, const HEAD_SIZE: usize>(
        &mut self,
        request: &HttpRequest<'_>,
        _body: &mut BodyReader<'_>,
        response: &mut ResponseWriter<'_, S, HEAD_SIZE>,
    ) -> Result<(), Error> {
        serve_owned(self.0, request, response).await
    }
}

/// Serve one request, then close the connection in the platform wrapper.
///
/// Request/head buffers are bounded to 4096/1024 bytes. File bodies stream with
/// backpressure through [`STREAM_BUFFER_SIZE`] bytes. GET/HEAD, directory index
/// lookup and conditional requests are provided by nanofish. No compression is
/// generated here; a store should expose already-decoded native bytes, or an
/// explicitly named compressed file with its own content type.
///
/// # Errors
/// Returns parsing, transport, storage, or response-framing errors. After the
/// response head has been sent, the wrapper must close on error, not append a
/// second response. Dropping this future cancels the request.
pub async fn serve_connection<S: Read + Write, F: FileStore>(
    stream: &mut S,
    files: &F,
) -> Result<(), Error> {
    handle_http_stream_connection_with_sizes::<_, _, 4096, 1024>(stream, &mut Files(files)).await
}

/// Invalid or unsupported local source URI.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SourceUriError;

impl core::fmt::Display for SourceUriError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("expected an absolute local file:// URI without query, fragment, or NUL")
    }
}

impl core::error::Error for SourceUriError {}

/// Decode a local `file:///absolute/path` (or `file://localhost/path`) into a
/// caller buffer. No filesystem is accessed. Remote authorities are rejected.
pub fn file_uri_path<'a>(uri: &str, buffer: &'a mut [u8]) -> Result<&'a str, SourceUriError> {
    let rest = uri.strip_prefix("file://").ok_or(SourceUriError)?;
    let path = if rest.starts_with('/') {
        rest
    } else {
        let slash = rest.find('/').ok_or(SourceUriError)?;
        if !rest[..slash].eq_ignore_ascii_case("localhost") {
            return Err(SourceUriError);
        }
        &rest[slash..]
    };
    if path.contains(['?', '#']) {
        return Err(SourceUriError);
    }
    let decoded = nanofish::percent_decode(path, buffer).map_err(|_| SourceUriError)?;
    if decoded.as_bytes().contains(&0) {
        return Err(SourceUriError);
    }
    Ok(decoded)
}
