//! Signed notification-only policy. The board has no writable collection store yet.
use alloc::{vec, vec::Vec};
use core::net::SocketAddrV4;
use embassy_net::{Stack, tcp::TcpSocket};
use embassy_time::{Duration, Timer, with_timeout};
use esp_println::println;
use omnipotent_sync::{Config, Error, Origin, Result, Verified, Watch, decode, lan::Lan};

const MAX_ROOT: usize = 4096;
const MAX_ORIGINS: usize = 3;

async fn poll(stack: Stack<'static>, origin: &Origin, state: &mut Watch) -> Result<Verified> {
    let pin = decode(&origin.publisher)?;
    let address: SocketAddrV4 = origin
        .url
        .strip_prefix("http://")
        .ok_or(Error::Unsupported)?
        .parse()
        .map_err(|_| Error::Invalid)?;
    if !address.ip().is_private() || address.port() == 0 {
        return Err(Error::Unsupported);
    }
    let mut rx = [0; 2048];
    let mut tx = [0; 512];
    let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
    socket
        .connect((
            embassy_net::Ipv4Address::from(address.ip().octets()),
            address.port(),
        ))
        .await
        .map_err(|_| Error::Io)?;
    Lan::new(socket, address)?.poll(&pin, state, MAX_ROOT).await
}

#[embassy_executor::task]
pub async fn watch(stack: Stack<'static>, raw: &'static str) {
    let Ok(config) = serde_json::from_str::<Config>(raw) else {
        println!("invalid sync configuration");
        return;
    };
    if !(1..=MAX_ORIGINS).contains(&config.indexes.len())
        || !(1..=32).contains(&config.subscriptions.len())
    {
        println!("invalid sync list sizes");
        return;
    }
    let mut states: Vec<_> = config.indexes.iter().map(|_| Watch::default()).collect();
    let mut known = vec![0u64; config.subscriptions.len()];
    loop {
        stack.wait_config_up().await;
        let mut indexes = Vec::new();
        for (i, (origin, state)) in config.indexes.iter().zip(&mut states).enumerate() {
            match with_timeout(Duration::from_secs(20), poll(stack, origin, state)).await {
                Ok(Ok(index)) => indexes.push(index),
                Ok(Err(e)) => println!("sync index {}: {:?}", i, e),
                Err(_) => println!("sync index {}: timeout", i),
            }
        }
        for (sub, generation) in config.subscriptions.iter().zip(&mut known) {
            match sub.select(&indexes) {
                Ok(Some((_, r))) if r.generation > *generation => {
                    println!(
                        "sync advertised {} generation={} bytes={}",
                        r.id, r.generation, r.bytes
                    );
                    *generation = r.generation;
                }
                Err(e) => println!("sync subscription: {:?}", e),
                _ => {}
            }
        }
        drop(indexes);
        Timer::after(Duration::from_secs(900)).await;
    }
}
