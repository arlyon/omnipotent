#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_net::{Runner, StackResources};
#[cfg(not(feature = "flash-library"))]
use embassy_net::{Stack, tcp::TcpSocket};
#[cfg(not(feature = "flash-library"))]
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    semaphore::{GreedySemaphore, Semaphore},
};
#[cfg(not(feature = "flash-library"))]
use embassy_time::with_timeout;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::{clock::CpuClock, ram, rng::Rng, timer::timg::TimerGroup};
use esp_println::println;
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, ControllerConfig, Interface, WifiController,
    sta::StationConfig,
};
use omnipotent_display::{Edition, Icon, Screen, waveshare::Panel};
use static_cell::{ConstStaticCell, StaticCell};

#[cfg(feature = "https-library")]
mod clock;
#[cfg(not(feature = "https-library"))]
mod http;
#[cfg(feature = "https-library")]
mod https;
#[cfg(feature = "flash-library")]
mod mirror;
#[cfg(feature = "sync")]
extern crate alloc;
#[cfg(feature = "flash-library")]
mod high_bank;
#[cfg(feature = "flash-library")]
mod library;
#[cfg(all(feature = "sync", not(feature = "flash-library")))]
mod sync;

esp_bootloader_esp_idf::esp_app_desc!();

// These values are baked into the image. Never print them.
const SSID: Option<&str> = option_env!("OMNIPOTENT_WIFI_SSID");
const PASSWORD: Option<&str> = option_env!("OMNIPOTENT_WIFI_PASSWORD");
const RECLAIMED_RAM_SIZE: usize = {
    let range = esp_metadata_generated::memory_range!("DRAM2_UNINIT");
    range.end - range.start
};
#[cfg(not(feature = "flash-library"))]
static ACTIVE_REQUESTS: GreedySemaphore<CriticalSectionRawMutex> = GreedySemaphore::new(2);

const EDITION: Edition = match option_env!("OMNIPOTENT_EDITION") {
    None => Edition::BlackYellow,
    Some(name) => match name.as_bytes() {
        b"black-yellow" => Edition::BlackYellow,
        b"red-white" => Edition::RedWhite,
        _ => panic!("OMNIPOTENT_EDITION must be black-yellow or red-white"),
    },
};

// A1 carrier routing and S31 GPIO assignments are still on release hold
// (hardware/README.md). Stage the native command payload without driving pins
// or acknowledging a refresh that has not happened.
fn stage_display(panel: &mut Panel, screen: Screen<'_>) {
    if let Some([(_, frame), _]) = panel.prepare(&screen, EDITION) {
        println!(
            "E-paper: {} ({} bytes staged, no panel I/O)",
            screen.title,
            frame.len()
        );
    }
}

#[esp_hal::main]
async fn main(spawner: Spawner) -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    // esp-alloc selects the first suitable region. Keep ordinary HTTPS allocations
    // (including TLS session state) out of the radio's internal-only heap.
    #[cfg(feature = "https-library")]
    esp_alloc::psram_allocator!(peripherals.PSRAM, esp_hal::psram);
    esp_alloc::heap_allocator!(#[ram(reclaimed)] size: RECLAIMED_RAM_SIZE);
    esp_alloc::heap_allocator!(size: 36 * 1024);
    #[cfg(all(feature = "flash-library", not(feature = "https-library")))]
    esp_alloc::psram_allocator!(peripherals.PSRAM, esp_hal::psram);
    let timer = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timer.timer0);

    println!("Omnipotent S31: booted");
    static PANEL: ConstStaticCell<Panel> = ConstStaticCell::new(Panel::new());
    let panel = PANEL.take();
    // A credential-free image is useful for testing boot and serial alone.
    let (Some(ssid), Some(password)) = (SSID, PASSWORD) else {
        println!(
            "Wi-Fi disabled: set OMNIPOTENT_WIFI_SSID and OMNIPOTENT_WIFI_PASSWORD at build time"
        );
        stage_display(
            panel,
            Screen::new(Icon::Moon, "OMNIPOTENT", "OFFLINE", "Wi-Fi disabled"),
        );
        core::future::pending().await
    };
    let ssid = ssid
        .try_into()
        .unwrap_or_else(|_| panic!("Invalid Wi-Fi SSID"));
    let password = password
        .try_into()
        .unwrap_or_else(|_| panic!("Invalid Wi-Fi password"));
    let station = Config::Station(
        StationConfig::default()
            .with_ssid(ssid)
            .with_authentication(AuthenticationMethodConfig::Wpa2Personal(password)),
    );
    let interface = Interface::station();
    let controller = WifiController::new(
        peripherals.WIFI,
        ControllerConfig::default().with_initial_config(station),
    )
    .unwrap_or_else(|_| panic!("Wi-Fi initialization failed"));

    let rng = Rng::new();
    let seed = (u64::from(rng.random()) << 32) | u64::from(rng.random());
    static RESOURCES: StaticCell<StackResources<10>> = StaticCell::new();
    let (stack, runner) = embassy_net::new(
        interface,
        embassy_net::Config::dhcpv4(Default::default()),
        RESOURCES.init(StackResources::new()),
        seed,
    );
    println!("Omnipotent S31: joining Wi-Fi");
    spawner.spawn(connection(controller, panel).expect("Wi-Fi task allocation failed"));
    spawner.spawn(network(runner).expect("Network task allocation failed"));
    #[cfg(feature = "flash-library")]
    {
        if let Err(error) = library::run(stack, peripherals.FLASH).await {
            println!("library disabled: {:?}", error);
        }
        core::future::pending().await
    }
    #[cfg(all(feature = "sync", not(feature = "flash-library")))]
    if let Some(config) = option_env!("OMNIPOTENT_SYNC_CONFIG") {
        spawner.spawn(sync::watch(stack, config).expect("Sync task allocation failed"));
    }

    // Two active connections plus one accepted backlog slot, as on C6.
    #[cfg(not(feature = "flash-library"))]
    for _ in 0..3 {
        spawner.spawn(http(stack).expect("HTTP task allocation failed"));
    }
    #[cfg(not(feature = "flash-library"))]
    loop {
        stack.wait_config_up().await;
        if let Some(config) = stack.config_v4() {
            println!("OPDS ready: http://{}/opds", config.address.address());
        }
        stack.wait_config_down().await;
    }
}

#[cfg(not(feature = "flash-library"))]
#[embassy_executor::task(pool_size = 3)]
async fn http(stack: Stack<'static>) {
    let mut rx = [0; 4096];
    let mut tx = [0; 4096];
    let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
    socket.set_timeout(Some(Duration::from_secs(30)));
    loop {
        stack.wait_config_up().await;
        if socket.accept(80).await.is_err() {
            Timer::after(Duration::from_millis(100)).await;
            continue;
        }
        let Ok(Ok(_permit)) =
            with_timeout(Duration::from_secs(5), ACTIVE_REQUESTS.acquire(1)).await
        else {
            socket.abort();
            let _ = with_timeout(Duration::from_secs(1), socket.flush()).await;
            continue;
        };
        let mut files = omnipotent_nanofish::Files(&omnipotent_nanofish::sample::FILES);
        if http::serve_handler(&mut socket, &mut files, Duration::from_secs(30))
            .await
            .is_ok()
        {
            socket.close();
            let _ = with_timeout(Duration::from_secs(2), socket.flush()).await;
        }
        socket.abort();
        // Embassy requires flushing the reset before reusing a socket.
        let _ = with_timeout(Duration::from_secs(1), socket.flush()).await;
    }
}

#[embassy_executor::task]
async fn connection(mut controller: WifiController<'static>, panel: &'static mut Panel) {
    loop {
        stage_display(
            panel,
            Screen::new(Icon::Radio, "WI-FI", "JOINING", "Connecting"),
        );
        if controller.connect_async().await.is_ok() {
            println!("Wi-Fi connected");
            stage_display(
                panel,
                Screen::new(Icon::Radio, "WI-FI", "ON AIR", "Wi-Fi connected"),
            );
            #[cfg(feature = "flash-library")]
            {
                let samples = async {
                    loop {
                        library::signal(controller.rssi().ok());
                        Timer::after_secs(10).await;
                    }
                };
                let _ = embassy_futures::select::select(
                    controller.wait_for_disconnect_async(),
                    samples,
                )
                .await;
                library::disconnected();
            }
            #[cfg(not(feature = "flash-library"))]
            let _ = controller.wait_for_disconnect_async().await;
            println!("Wi-Fi disconnected; reconnecting");
        } else {
            println!("Wi-Fi connection failed; retrying");
        }
        stage_display(
            panel,
            Screen::new(Icon::Radio, "WI-FI", "OFFLINE", "Retrying"),
        );
        Timer::after(Duration::from_secs(5)).await;
    }
}

#[embassy_executor::task]
async fn network(mut runner: Runner<'static, Interface>) {
    runner.run().await;
}
