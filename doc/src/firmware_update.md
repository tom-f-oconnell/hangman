# Firmware updates

Hangman's firmware can be updated over BLE using Nordic's [Secure DFU protocol][DFU]. The
calibration is kept.

The application receives the new firmware and stores it in an unused part of flash. A small
bootloader based on [embassy-boot][embassy-boot] then swaps it with the old firmware. If the new
firmware doesn't get as far as advertising, the bootloader swaps the old firmware back at the next
reset.

This needs a chip with at least 512 kB of flash, like the one on P1.0. Hangman still works without
the bootloader, but it'll reject updates.

⚠️ Updates aren't authenticated. Anyone within range can update the firmware while Hangman is
awake and not connected to anything else.

## Installing the bootloader

This only needs to be done once and requires a debugger. Follow the [bringup](./bringup.md)
instructions first if the SoftDevice isn't already flashed. Don't erase the whole chip if you want
to keep the calibration.

1. Flash the application from the `hangman` directory:

   ```sh
   DEFMT_LOG=info cargo run --release --bin proto1_0 --features nrf52832
   ```

1. Flash the bootloader from the `hangman_boot` directory:

   ```sh
   cargo run --release --features nrf52832
   ```

   This also writes the bootloader's address to UICR so that it gets started at reset.
1. Power cycle Hangman.

The nRF52840 boards work the same way using `--features nrf52840 --no-default-features`, but if
Nordic's Open Bootloader is installed, its address has to be erased from UICR first. Note that the
USB dongle's supply voltage setting is also stored in UICR.

## Updating

1. Install [cargo-binutils][cargo-binutils] and [nRF Util][nRF Util] along with its `nrf5sdk-tools`
command.
1. Build the new firmware and package it from the `hangman` directory:

   ```sh
   cargo objcopy --release --bin proto1_0 --features nrf52832 -- -O ihex out.hex
   nrfutil nrf5sdk-tools pkg generate --hw-version 52 --sd-req 0x0102 --application-version 1 \
     --application out.hex hangman.zip
   ```

   nRF Util will warn that the package isn't signed. The versions passed to it aren't checked, so
   make sure to build for the right board.
1. Copy `hangman.zip` to your phone and install the nRF Device Firmware Update or nRF Connect app.
1. Wake up Hangman by pressing the power button.
1. Select `hangman.zip` and Hangman in the app and start the update. Hangman will be named something
starting with `Progressor`.
1. Hangman disconnects once it has received the update. Give it up to 30 seconds to install the
update, after which it'll start advertising again.

## Tips

* If the update fails part way through, wake up Hangman and try again. The old firmware is still
there. Enabling packet receipt notifications in the app's settings slows down the transfer and might
help.
* If Hangman doesn't come back after an update, remove and reinsert the batteries to go back to the
old firmware.
* If the power gets cut while an update is being installed, the bootloader picks up where it left
off.

[DFU]: https://docs.nordicsemi.com/r/bundle/nrf5_sdk_v17.1.0/page/lib_dfu_transport_ble.html
[cargo-binutils]: https://github.com/rust-embedded/cargo-binutils
[embassy-boot]: https://embassy.dev/book/#_bootloader
[nRF Util]: https://www.nordicsemi.com/Products/Development-tools/nRF-Util
