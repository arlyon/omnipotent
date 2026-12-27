//! HTTPS-only transport; the API stays in the shared application.
use alloc::{boxed::Box, vec};
use embassy_net::{Stack, tcp::TcpSocket};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embassy_time::{Duration, Timer, with_timeout};
use embedded_io_async::{Read, Write};
use esp_hal::rng::Trng;
use mbedtls_rs::{
    Certificate, Credentials, PrivateKey, ServerSessionConfig, Session, SessionConfig, Tls, X509,
};
use nanofish::{
    BodyLength, BodyReader, HttpHeader, HttpMethod, HttpRequest, ResponseWriter, StatusCode,
    StreamingHandler,
};

use omnipotent_sync::{
    api::Hosting,
    library::{App, Backend},
};
include!(env!("OMNIPOTENT_UI_ASSETS"));

struct Site<'a, A>(&'a Mutex<NoopRawMutex, A>);
impl<B: Backend + Copy> StreamingHandler for Site<'_, App<'_, B>> {
    async fn handle<S: Read + Write, const N: usize>(
        &mut self,
        req: &HttpRequest<'_>,
        body: &mut BodyReader<'_>,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> Result<(), nanofish::Error> {
        let path = req.route_path();
        if matches!(req.method, HttpMethod::GET | HttpMethod::HEAD) {
            if matches!(
                path,
                "/" | "/index.html" | "/map" | "/settings" | "/sources" | "/collections"
            ) || (path.starts_with("/collections/") && path.contains("/articles/"))
            {
                // Release the shared workspace before writing to a slow client.
                let seed = {
                    let mut app = self.0.lock().await;
                    app.backend.poll();
                    app.bootstrap().ok()
                };
                // JSON is inert, but HTML still recognizes a literal </script> in a string.
                let json = serde_json::to_string(&seed)
                    .expect("serializable bootstrap")
                    .replace('<', "\\u003c");
                let (before, after) = SHELL
                    .split_once("null</script>")
                    .expect("checked by pack_ui");
                let parts = [before, &json, "</script>", after];
                out.send_head(
                    StatusCode::Ok,
                    &[
                        HttpHeader::content_type("text/html; charset=utf-8"),
                        HttpHeader::new("Cache-Control", "private, no-store"),
                        HttpHeader::new("X-Content-Type-Options", "nosniff"),
                        HttpHeader::new("Referrer-Policy", "no-referrer"),
                        HttpHeader::new("X-Frame-Options", "DENY"),
                        HttpHeader::new("Cross-Origin-Opener-Policy", "same-origin"),
                        HttpHeader::new("Cross-Origin-Embedder-Policy", "credentialless"),
                    ],
                    BodyLength::Known(parts.iter().map(|s| s.len()).sum()),
                )
                .await?;
                for part in parts {
                    for chunk in part.as_bytes().chunks(8192) {
                        out.write(chunk).await?;
                    }
                }
                return Ok(());
            }
            if path == "/model/embeddinggemma2-q4-daa72c51/manifest.json" {
                let data =
                    serde_json::to_vec(&Hosting::BROWSER_ONLY).expect("serializable manifest");
                out.send_head(
                    StatusCode::Ok,
                    &[HttpHeader::content_type("application/json")],
                    BodyLength::Known(data.len()),
                )
                .await?;
                return out.write(&data).await;
            }
            if let Some((mime, bytes)) = asset(path) {
                let cache = if path.starts_with("/assets/") || path.starts_with("/inference/") {
                    "public,max-age=31536000,immutable"
                } else {
                    "no-cache"
                };
                out.send_head(
                    StatusCode::Ok,
                    &[
                        HttpHeader::content_type(mime),
                        HttpHeader::new("Content-Encoding", "br"),
                        HttpHeader::new("Cross-Origin-Embedder-Policy", "credentialless"),
                        HttpHeader::new("Cache-Control", cache),
                        HttpHeader::new("X-Content-Type-Options", "nosniff"),
                        HttpHeader::new("Referrer-Policy", "no-referrer"),
                        HttpHeader::new("X-Frame-Options", "DENY"),
                    ],
                    BodyLength::Known(bytes.len()),
                )
                .await?;
                for chunk in bytes.chunks(8192) {
                    out.write(chunk).await?;
                }
                return Ok(());
            }
        }
        let (reply, backend) = {
            let mut app = self.0.lock().await;
            (app.prepare(req, body, out).await?, app.backend)
        };
        reply.send(&backend, out).await
    }
}

pub fn init() -> Tls<'static> {
    crate::clock::install();
    let rng = Trng::try_new().expect("Wi-Fi entropy source unavailable");
    Tls::new(Box::leak(Box::new(rng))).expect("TLS initialization")
}

pub async fn serve(stack: Stack<'static>, app: App<'_, impl Backend + Copy>, tls: &Tls<'_>) {
    let cfg = SessionConfig::Server(ServerSessionConfig::new(Credentials {
        certificate: Certificate::new_no_copy(include_bytes!(env!("OMNIPOTENT_CERT_DER")))
            .expect("device certificate"),
        private_key: PrivateKey::new(X509::DER(include_bytes!(env!("OMNIPOTENT_KEY_DER"))), None)
            .expect("device key"),
    }));
    let api = Mutex::new(app);
    // Browsers open several connections concurrently. Only API calls need the search workspace.
    // Allocate the socket pool together so it cannot fragment the small internal
    // heap that the radio needs for DMA buffers.
    const SOCKET_BYTES: usize = 8192 + 16384;
    let mut pool = vec![0u8; 6 * SOCKET_BYTES];
    let mut buffers = pool.chunks_exact_mut(SOCKET_BYTES);
    let listeners = core::array::from_fn::<_, 6, _>(|_| {
        let (rx, tx) = buffers.next().unwrap().split_at_mut(8192);
        let (api, cfg) = (&api, &cfg);
        Box::pin(async move {
            let mut site = Site(api);
            loop {
                stack.wait_config_up().await;
                let mut socket = TcpSocket::new(stack, &mut *rx, &mut *tx);
                socket.set_timeout(Some(Duration::from_secs(20)));
                if socket.accept(443).await.is_err() {
                    Timer::after_millis(20).await;
                    continue;
                }
                let serve = async {
                    let mut session =
                        Session::new(tls.reference(), &mut socket, cfg).map_err(|_| ())?;
                    with_timeout(Duration::from_secs(20), session.connect())
                        .await
                        .map_err(|_| ())?
                        .map_err(|_| ())?;
                    nanofish::handle_http_stream_connection_with_sizes::<_, _, 4096, 1024>(
                        &mut session,
                        &mut site,
                    )
                    .await
                    .map_err(|_| ())?;
                    session.close().await.map_err(|_| ())
                };
                // TCP's inactivity timeout bounds stalled transfers, not total file size.
                if let Ok(()) = serve.await {
                    socket.close();
                    let _ = with_timeout(Duration::from_secs(2), socket.flush()).await;
                }
                socket.abort();
            }
        })
    });
    esp_println::println!(
        "HTTPS listening; internal bytes free: {}",
        esp_alloc::HEAP.free_caps(esp_alloc::MemoryCapability::Internal.into())
    );
    embassy_futures::join::join_array(listeners).await;
}
