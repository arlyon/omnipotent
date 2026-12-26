//! One connection per registry request; the UI server shares the TLS engine.
use embassy_net::{Stack, tcp::TcpSocket};
use embassy_time::{Duration, with_timeout};
use embedded_io_async::{ErrorKind, ErrorType, Read, Write};
#[cfg(feature = "https-library")]
use mbedtls_rs::{Certificate, ClientSessionConfig, Session, SessionConfig, TlsReference, X509};
use omnipotent_sync::{
    Error, MAX_INDEX, Result, Verified, Watch,
    device::{Network, Source},
    lan::{Endpoint, Lan},
};

const TIMEOUT: Duration = Duration::from_secs(30);
pub struct Mirror<'a> {
    pub stack: Stack<'static>,
    pub rx: &'a mut [u8],
    pub tx: [u8; 2048],
    #[cfg(feature = "https-library")]
    pub tls: TlsReference<'a>,
    #[cfg(feature = "https-library")]
    pub roots: Option<Certificate<'static>>,
}
pub enum Stream<'a> {
    Plain(TcpSocket<'a>),
    #[cfg(feature = "https-library")]
    Secure(Session<'a, TcpSocket<'a>>),
}
impl ErrorType for Stream<'_> {
    type Error = ErrorKind;
}
impl Read for Stream<'_> {
    async fn read(&mut self, b: &mut [u8]) -> core::result::Result<usize, ErrorKind> {
        match self {
            Self::Plain(s) => s.read(b).await.map_err(|_| ErrorKind::Other),
            #[cfg(feature = "https-library")]
            Self::Secure(s) => s.read(b).await.map_err(|_| ErrorKind::Other),
        }
    }
}
impl Write for Stream<'_> {
    async fn write(&mut self, b: &[u8]) -> core::result::Result<usize, ErrorKind> {
        match self {
            Self::Plain(s) => s.write(b).await.map_err(|_| ErrorKind::Other),
            #[cfg(feature = "https-library")]
            Self::Secure(s) => s.write(b).await.map_err(|_| ErrorKind::Other),
        }
    }
    async fn flush(&mut self) -> core::result::Result<(), ErrorKind> {
        match self {
            Self::Plain(s) => s.flush().await.map_err(|_| ErrorKind::Other),
            #[cfg(feature = "https-library")]
            Self::Secure(s) => s.flush().await.map_err(|_| ErrorKind::Other),
        }
    }
}
impl Mirror<'_> {
    async fn connect<'a>(&'a mut self, url: &str) -> Result<Lan<Stream<'a>>> {
        let endpoint = Endpoint::parse(url)?;
        let mut socket = TcpSocket::new(self.stack, &mut self.rx, &mut self.tx);
        socket.set_timeout(Some(TIMEOUT));
        if !endpoint.tls {
            let ip = endpoint
                .host
                .parse::<core::net::Ipv4Addr>()
                .map_err(|_| Error::Invalid)?;
            if !ip.is_private() {
                return Err(Error::Unsupported);
            }
            socket
                .connect((ip, endpoint.port))
                .await
                .map_err(|_| Error::Io)?;
            return Ok(Lan::connected(Stream::Plain(socket), &endpoint));
        }
        #[cfg(not(feature = "https-library"))]
        return Err(Error::Unsupported);
        #[cfg(feature = "https-library")]
        {
            use alloc::ffi::CString;
            use core::ffi::CStr;
            use embassy_net::dns::DnsQueryType;
            use esp_println::println;
            crate::clock::sync(self.stack)
                .await
                .inspect_err(|_| println!("index: UTC unavailable"))?;
            if self.roots.is_none() {
                let pem = concat!(include_str!(env!("OMNIPOTENT_CA_PEM")), "\0");
                let pem = CStr::from_bytes_with_nul(pem.as_bytes()).map_err(|_| Error::Invalid)?;
                self.roots = Some(Certificate::new(X509::PEM(pem)).map_err(|e| {
                    println!("index: invalid CA store {:?}", e);
                    Error::Invalid
                })?);
            }
            let addresses = self
                .stack
                .dns_query(endpoint.host, DnsQueryType::A)
                .await
                .map_err(|_| {
                    println!("index: DNS failed");
                    Error::Io
                })?;
            let mut connected = false;
            for addr in addresses {
                if matches!(
                    with_timeout(
                        Duration::from_secs(6),
                        socket.connect((addr, endpoint.port))
                    )
                    .await,
                    Ok(Ok(()))
                ) {
                    connected = true;
                    break;
                }
                socket.abort();
            }
            if !connected {
                println!("index: TCP failed");
                return Err(Error::Io);
            }
            let config = SessionConfig::Client(ClientSessionConfig {
                ca_chain: self.roots.clone(),
                ..ClientSessionConfig::new()
            });
            let mut session = Session::new(self.tls, socket, &config).map_err(|_| Error::Io)?;
            let host = CString::new(endpoint.host).map_err(|_| Error::Invalid)?;
            session.set_server_name(&host).map_err(|_| Error::Invalid)?;
            if let Err(e) = session.connect().await {
                println!(
                    "index: TLS {:?}, verify {}",
                    e,
                    session.tls_verification_details()
                );
                return Err(Error::Io);
            }
            Ok(Lan::connected(Stream::Secure(session), &endpoint))
        }
    }
}
impl Network for Mirror<'_> {
    type Body<'a>
        = Lan<Stream<'a>>
    where
        Self: 'a;
    async fn poll(
        &mut self,
        url: &str,
        publisher: Option<&str>,
        watch: &mut Watch,
    ) -> Result<Verified> {
        with_timeout(TIMEOUT, async {
            self.connect(url)
                .await?
                .observe(publisher, watch, MAX_INDEX)
                .await
        })
        .await
        .map_err(|_| Error::Io)?
    }
    async fn body<'a>(&'a mut self, source: &Source) -> Result<Self::Body<'a>> {
        with_timeout(TIMEOUT, self.connect(&source.url))
            .await
            .map_err(|_| Error::Io)?
    }
}
