//! Real loopback + Nanofish + one persistent search worker. The fixture's
//! /search maps to a fixed vector, not a proposed public query protocol.
use embedded_io_async::{Read, Write};
use nanofish::{
    BodyLength, BodyReader, Error, HttpRequest, ResponseWriter, StatusCode, StreamingHandler,
};
use omnipotent_core::jobs::{Completion, Jobs, Ticket};
use omnipotent_format::bundle::{Header, Lut, inverse_norm};
use omnipotent_index::{Batch, Budget, Candidates, Codes, Cursor, Index, Kernel, Work};
use omnipotent_linux::serve_handler;
use omnipotent_nanofish::{Outcome, Route, sample, try_handle};
use std::{io::ErrorKind, sync::mpsc, thread, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::timeout,
};
use zerocopy::IntoBytes;

const LIMIT: Duration = Duration::from_secs(5);
const ROWS: usize = 4096;
const QUERY: [i8; 256] = [1; 256];
const BUDGET: Budget = Budget {
    roots: 1,
    lists: 1,
    shortlist: 10,
    scan_bytes: 131072,
    block_bytes: 512,
};

fn fixture() -> Vec<u8> {
    let header = Header::new(1, 0, "loopback", 7, 8);
    let mut bytes = header.as_bytes().to_vec();
    bytes.extend(
        [0, ROWS as u32, inverse_norm(&QUERY)]
            .map(u32::to_le_bytes)
            .as_bytes(),
    );
    bytes.resize(header.directory_len(), 0);
    bytes.extend(QUERY.as_bytes());
    bytes.resize(bytes.len() + 65536 + ROWS * 32, 0);
    for _ in 0..ROWS {
        bytes.extend(QUERY.as_bytes());
    }
    for _ in 0..ROWS {
        bytes.extend(inverse_norm(&QUERY).to_le_bytes());
    }
    bytes
}

struct Job<'a> {
    ticket: Ticket<'a>,
    reply: oneshot::Sender<Completion<'a, u32>>,
}
struct Host<'a> {
    jobs: &'a Jobs<1>,
    queue: mpsc::SyncSender<Job<'a>>,
}
impl StreamingHandler for Host<'_> {
    async fn handle<S: Read + Write, const N: usize>(
        &mut self,
        req: &HttpRequest<'_>,
        _: &mut BodyReader<'_>,
        out: &mut ResponseWriter<'_, S, N>,
    ) -> Result<(), Error> {
        if try_handle(&[Route::exact("/opds")], &sample::FILES, req, out).await? == Outcome::Handled
        {
            return Ok(());
        }
        assert_eq!(req.route_path(), "/search");
        let Some((owner, ticket)) = self.jobs.submit() else {
            return out
                .send_head(StatusCode::ServiceUnavailable, &[], BodyLength::Known(0))
                .await;
        };
        let (reply, rx) = oneshot::channel();
        self.queue.try_send(Job { ticket, reply }).unwrap();
        // No explicit cancel call: only the handler future owns the request.
        let row = owner.accept(rx.await.unwrap()).ok().unwrap();
        out.send_head(StatusCode::Ok, &[], BodyLength::Known(4))
            .await?;
        out.write(&row.to_le_bytes()).await
    }
}

#[tokio::test]
async fn active_response_can_outlive_the_idle_timeout() {
    struct Streaming;
    impl StreamingHandler for Streaming {
        async fn handle<S: Read + Write, const N: usize>(
            &mut self,
            _: &HttpRequest<'_>,
            _: &mut BodyReader<'_>,
            out: &mut ResponseWriter<'_, S, N>,
        ) -> Result<(), Error> {
            out.send_head(StatusCode::Ok, &[], BodyLength::Known(8))
                .await?;
            for byte in b"streamed" {
                tokio::time::sleep(Duration::from_millis(50)).await;
                out.write(core::slice::from_ref(byte)).await?;
            }
            Ok(())
        }
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (socket, _) = listener.accept().await.unwrap();
    client
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .await
        .unwrap();
    serve_handler(socket, &mut Streaming, Duration::from_millis(250))
        .await
        .unwrap();
    let mut bytes = Vec::new();
    client.read_to_end(&mut bytes).await.unwrap();
    assert!(bytes.ends_with(b"streamed"));
}

// Stop inside the first real scoring page, without sleeps or a timing race.
struct Gate {
    started: Option<oneshot::Sender<()>>,
    resume: mpsc::Receiver<()>,
    rows: usize,
    joined: bool,
}
impl Kernel for Gate {
    fn scan(
        &mut self,
        top: &mut Candidates,
        batch: Batch,
        lut: &Lut,
        _: &[[i32; 256]; 32],
        codes: Codes<'_>,
    ) {
        top.score(batch, lut, codes.rows());
        self.rows += codes.rows().len();
        if let Some(tx) = self.started.take() {
            tx.send(()).unwrap();
            self.resume.recv_timeout(LIMIT).unwrap();
        }
    }
    fn finish_scan(&mut self, _: &mut Candidates) {
        self.joined = true;
    }
}

fn worker(queue: mpsc::Receiver<Job<'_>>, mut gate: Gate, ack: oneshot::Sender<bool>) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let data = fixture();
    let mut io = [Cursor::new(&data)];
    let mut memory = [0; 2048];
    let mut index = Index::new(&mut memory, 1).unwrap();
    let mut work = Work::NEW;
    rt.block_on(index.mount(0, &mut io[0], &mut work)).unwrap();
    let mut ack = Some(ack);
    for job in queue {
        gate.rows = 0;
        gate.joined = false;
        let active = job.ticket.start().unwrap();
        let token = active.token();
        let result = rt.block_on(index.search_cancellable(
            &mut io,
            &mut work,
            &mut gate,
            &QUERY,
            BUDGET,
            || token.is_cancelled(),
        ));
        assert!(gate.joined);
        let stopped = match result {
            Err(omnipotent_index::Error::Cancelled) => {
                assert!(token.is_cancelled());
                assert!((1..=2048).contains(&gate.rows));
                assert!(job.reply.is_closed());
                drop(active);
                true
            }
            Ok(result) => {
                assert_eq!(gate.rows, ROWS);
                let reply = active.finish(result.hits[0].row).unwrap();
                assert!(job.reply.send(reply).is_ok());
                false
            }
            Err(error) => panic!("unexpected search error: {error}"),
        };
        if let Some(tx) = ack.take() {
            tx.send(stopped).unwrap();
        }
    }
}

async fn connect(listener: &TcpListener, path: &str) -> (TcpStream, TcpStream) {
    let mut client = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (socket, _) = listener.accept().await.unwrap();
    client
        .write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes())
        .await
        .unwrap();
    (client, socket)
}

async fn exchange(listener: &TcpListener, host: &mut Host<'_>, path: &str, status: u16) {
    let (mut client, socket) = connect(listener, path).await;
    serve_handler(socket, host, LIMIT).await.unwrap();
    let mut bytes = Vec::new();
    client.read_to_end(&mut bytes).await.unwrap();
    assert!(bytes.starts_with(format!("HTTP/1.1 {status}").as_bytes()));
    if path == "/opds" {
        assert!(bytes.ends_with(sample::CATALOG));
    }
    if path == "/search" && status == 200 {
        assert!(bytes.ends_with(&0u32.to_le_bytes()));
    }
}

#[derive(Clone, Copy)]
enum End {
    Reset,
    Deadline,
    Abort,
    HalfClose,
}

fn exercise(end: End) {
    let jobs = Jobs::<1>::new();
    thread::scope(|scope| {
        let (queue, rx) = mpsc::sync_channel(1);
        let (started, ready) = oneshot::channel();
        let (release, resume) = mpsc::channel();
        let (ack, stopped) = oneshot::channel();
        let gate = Gate {
            started: Some(started),
            resume,
            rows: 0,
            joined: false,
        };
        scope.spawn(move || worker(rx, gate, ack));
        let mut host = Host { jobs: &jobs, queue };
        let mut concurrent = Host {
            jobs: &jobs,
            queue: host.queue.clone(),
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let (mut client, socket) = connect(&listener, "/search").await;
            let deadline = if matches!(end, End::Deadline) {
                Duration::from_millis(500)
            } else {
                LIMIT
            };
            let mut server = Box::pin(serve_handler(socket, &mut host, deadline));
            tokio::select! {
                result = &mut server => panic!("server finished before search: {result:?}"),
                ready = ready => ready.unwrap(),
            }
            match end {
                End::Reset => {
                    client.set_zero_linger().unwrap();
                    drop(client);
                    let err = timeout(Duration::from_secs(2), &mut server)
                        .await
                        .unwrap()
                        .unwrap_err();
                    assert_eq!(err.kind(), ErrorKind::ConnectionReset);
                }
                End::Deadline => {
                    assert_eq!(
                        server.as_mut().await.unwrap_err().kind(),
                        ErrorKind::TimedOut
                    );
                    assert_eq!(client.read(&mut [0; 1]).await.unwrap(), 0);
                }
                End::Abort => (),
                End::HalfClose => {
                    client.shutdown().await.unwrap();
                    assert!(
                        timeout(Duration::from_millis(20), &mut server)
                            .await
                            .is_err()
                    );
                    release.send(()).unwrap();
                    server.as_mut().await.unwrap();
                    let mut bytes = Vec::new();
                    client.read_to_end(&mut bytes).await.unwrap();
                    assert!(bytes.starts_with(b"HTTP/1.1 200"));
                    assert!(bytes.ends_with(&0u32.to_le_bytes()));
                }
            }
            drop(server);
            if !matches!(end, End::HalfClose) {
                // Still busy until the worker observes cancellation and joins.
                exchange(&listener, &mut concurrent, "/search", 503).await;
                exchange(&listener, &mut concurrent, "/opds", 200).await;
                release.send(()).unwrap();
            }
            assert_eq!(
                timeout(LIMIT, stopped).await.unwrap().unwrap(),
                !matches!(end, End::HalfClose)
            );
            exchange(&listener, &mut host, "/search", 200).await;
        });
    });
}

#[test]
fn reset_cancels_in_flight_search() {
    exercise(End::Reset);
}
#[test]
fn deadline_cancels_in_flight_search() {
    exercise(End::Deadline);
}
#[test]
fn dropping_server_future_cancels_in_flight_search() {
    exercise(End::Abort);
}
#[test]
fn half_close_preserves_in_flight_search() {
    exercise(End::HalfClose);
}
