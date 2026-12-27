//! Nanofish connection driver for Embassy TCP. No read-side probing or
//! consumption: a FIN leaves the peer able to receive a response.
use core::{
    cell::{Cell, RefCell},
    future::poll_fn,
    pin::pin,
    task::Poll,
};
use embassy_futures::select::{Either, select};
use embassy_net::tcp::{Error, TcpSocket};
use embassy_time::{Duration, Instant, Timer};
use embedded_io_async::{ErrorType, Read, Write};

// Embassy's read/write/flush are cancellation-safe socket polls. Borrow for
// one poll only so the reset watcher can inspect the same socket between polls.
struct Stream<'a, 'b, 'c>(&'a RefCell<&'b mut TcpSocket<'c>>, &'a Cell<Instant>);
impl ErrorType for Stream<'_, '_, '_> {
    type Error = Error;
}
impl Read for Stream<'_, '_, '_> {
    async fn read(&mut self, bytes: &mut [u8]) -> Result<usize, Error> {
        poll_fn(|cx| pin!(self.0.borrow_mut().read(bytes)).poll(cx)).await
    }
}
impl Write for Stream<'_, '_, '_> {
    async fn write(&mut self, bytes: &[u8]) -> Result<usize, Error> {
        let n = poll_fn(|cx| pin!(self.0.borrow_mut().write(bytes)).poll(cx)).await?;
        if n != 0 {
            self.1.set(Instant::now());
        }
        Ok(n)
    }
    async fn flush(&mut self) -> Result<(), Error> {
        poll_fn(|cx| pin!(self.0.borrow_mut().flush()).poll(cx)).await
    }
}

async fn reset(socket: &RefCell<&mut TcpSocket<'_>>) {
    loop {
        let closed = poll_fn(|cx| {
            let s = socket.borrow();
            if !s.may_send() {
                return Poll::Ready(true);
            }
            // With no unread data this registers the same task's receive
            // waker, which smoltcp also wakes on connection state changes.
            pin!(s.wait_read_ready()).poll(cx).map(|()| false)
        })
        .await;
        if closed {
            return;
        }
        // Already-buffered data cannot register a readiness waker. Leave it
        // for the request parser and avoid spinning on a pipelined request.
        Timer::after_millis(1).await;
    }
}

#[derive(Debug)]
pub enum Failure {
    Reset,
    Deadline,
    Http,
}

/// The handler future must own any compute requests while awaiting results.
/// Losing the race drops it before control returns to the connection owner.
pub async fn serve_handler(
    socket: &mut TcpSocket<'_>,
    handler: &mut impl nanofish::StreamingHandler,
    deadline: Duration,
) -> Result<(), Failure> {
    let shared = RefCell::new(socket);
    let last = Cell::new(Instant::now());
    let idle = async {
        loop {
            Timer::at(last.get() + deadline).await;
            if last.get().elapsed() >= deadline {
                break;
            }
        }
    };
    let mut stream = Stream(&shared, &last);
    let serve = nanofish::handle_http_stream_connection_with_sizes::<_, _, 4096, 1024>(
        &mut stream,
        handler,
    );
    match select(idle, select(reset(&shared), serve)).await {
        Either::First(()) => Err(Failure::Deadline),
        Either::Second(Either::First(())) => Err(Failure::Reset),
        Either::Second(Either::Second(result)) => result.map_err(|_| Failure::Http),
    }
}
