# ESP32-S31 bring-up

This firmware serves the built-in OPDS 2.0 catalog and sample EPUB over HTTP on a local Wi-Fi network. It does not read an SD card or serve a user library. The ESP32-C6 firmware is a separate target and is not interchangeable with this image.

Use the repo's Rust toolchain (`1.99.1`) and an S31-aware `espflash` (`4.6.0` was used for offline image generation). The manifest pins an esp-rs revision with early S31 Wi-Fi support. The build and image can be checked without a board; boot and Wi-Fi still need a hardware smoke test.

## 1. Check boot and serial

From the repository root:

```sh
rustup target add riscv32imafc-unknown-none-elf
cd firmware/esp32s31
env -u OMNIPOTENT_WIFI_SSID -u OMNIPOTENT_WIFI_PASSWORD cargo build --locked --release
espflash flash --chip esp32s31 --monitor target/riscv32imafc-unknown-none-elf/release/omnipotent-esp32s31
```

Run Cargo from this directory so it picks up the target and linker config. Select the board's serial port if prompted. Expect `Omnipotent S31: booted`, then `Wi-Fi disabled`. If flashing works but the boot log is missing, check the board's USB/serial console and reset it with the monitor open.

## 2. Join Wi-Fi and download the sample

Use a WPA2-Personal test network with DHCP. The HTTP server is unauthenticated, so use a trusted LAN and do not forward its port. From the same directory, enter the network details without putting them in shell history (Bash):

```bash
(
  read -r -p 'Wi-Fi SSID: ' OMNIPOTENT_WIFI_SSID
  read -rs -p 'Wi-Fi password: ' OMNIPOTENT_WIFI_PASSWORD
  printf '\n'
  export OMNIPOTENT_WIFI_SSID OMNIPOTENT_WIFI_PASSWORD
  cargo build --locked --release
)
```

After a successful build, rerun the flash command above. Credentials are embedded in the firmware: don't distribute the resulting ELF, flash image, or build artifacts. Expect `Wi-Fi connected`, then `OPDS ready: http://<address>/opds`. From another device on the same LAN, substitute the printed address:

```sh
base=http://192.0.2.1
curl --fail --show-error --max-time 10 --include "$base/opds"
curl --fail --show-error --max-time 30 --output connection-check.epub "$base/books/connection-check.epub"
cmp connection-check.epub ../../crates/omnipotent-serve/sample/connection-check.epub
```

The feed should return `200 OK` with media type `application/opds+json`; `cmp` should exit successfully with no output. To check recovery, disconnect and restore the test access point, wait for a fresh `OPDS ready` line, and repeat the requests.
