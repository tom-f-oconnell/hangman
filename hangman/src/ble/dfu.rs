// Copyright 2023 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Firmware updates over BLE using Nordic's Secure DFU protocol
//!
//! The new image is received while the application is running and is written to a separate region
//! of flash. The bootloader (see `hangman_boot`) swaps it with the running image at the next reset.
//! If the new image doesn't make it to `confirm_update`, the bootloader swaps the old image back at
//! the reset after that.
//!
//! Despite the protocol's name, there's nothing secure about this. The init packet, which includes
//! the signature, is ignored.

use super::gatt_server;
use crate::{nonvolatile::SharedFlash, pac};
use aligned::{Aligned, A32};
use core::ops::Range;
use embassy_boot::{FirmwareState, FirmwareUpdaterConfig, State};
use embassy_embedded_hal::flash::partition::Partition;
use embassy_futures::select::{select, Either};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, channel::Channel, signal::Signal};
use embassy_time::{Duration, Timer};
use embedded_storage_async::nor_flash::ReadNorFlash;
use hangman_utils::vector_table;
use heapless::Vec;
use nrf_dfu_target::prelude::{
    DfuRequest, DfuResponse, DfuResult, DfuStatus, DfuTarget, FirmwareInfo, FirmwareType,
    HardwareInfo, ObjectType,
};
use nrf_softdevice::ble::{gatt_server::NotifyValueError, Connection};
use nrf_softdevice::{Flash, RawError};

/// Sized to hold the largest possible request or response
const CONTROL_PAYLOAD_SIZE: usize = 20;
const PACKET_PAYLOAD_SIZE: usize = super::ATT_MTU as usize - 3;
/// Number of bytes to collect before writing to flash. Must be a multiple of the word size.
// The SoftDevice has to fit flash writes in between connection events, so this should hold more
// than what a peer can send in a single connection event.
const WRITE_BUFFER_SIZE: usize = 256;
/// Leave enough room to buffer packets while waiting on flash writes
const MESSAGE_CHANNEL_SIZE: usize = 16;

pub(super) type ControlPayload = Vec<u8, CONTROL_PAYLOAD_SIZE>;
pub(super) type PacketPayload = Vec<u8, PACKET_PAYLOAD_SIZE>;
pub(super) type MessageChannel = Channel<NoopRawMutex, Message, MESSAGE_CHANNEL_SIZE>;
type FlashPartition = Partition<'static, NoopRawMutex, Flash>;

pub(super) enum Message {
    Control(ControlPayload),
    Packet(PacketPayload),
}

extern "C" {
    // Defined in memory.x
    static __bootloader_active_start: u32;
    static __bootloader_active_end: u32;
    static __bootloader_start: u32;
}

/// Region of flash that the application runs from
fn active_region() -> Range<u32> {
    let start = core::ptr::addr_of!(__bootloader_active_start) as u32;
    let end = core::ptr::addr_of!(__bootloader_active_end) as u32;
    start..end
}

/// Check if the MBR has been set up to start our bootloader
///
/// Without it, updates could be received but would never get installed.
fn is_bootloader_installed() -> bool {
    // SAFETY: UICR is only read from
    let bootloader_addr = unsafe { (*pac::UICR::ptr()).nrffw[0].read().bits() };
    bootloader_addr == core::ptr::addr_of!(__bootloader_start) as u32
}

/// Tell the bootloader to keep the running image if it was just installed
pub(super) async fn confirm_update(flash: &'static SharedFlash) {
    if !is_bootloader_installed() {
        return;
    }
    let config = FirmwareUpdaterConfig::from_linkerfile(flash);
    let mut buffer: Aligned<A32, [u8; 4]> = Aligned::default();
    let mut state = FirmwareState::new(config.state, &mut *buffer);
    match state.get_state().await {
        Ok(State::Swap) => {
            if state.mark_booted().await.is_ok() {
                defmt::info!("Firmware update confirmed");
            } else {
                defmt::error!("Failed to confirm firmware update");
            }
        }
        Ok(_) => (),
        Err(_) => defmt::error!("Failed to read bootloader state"),
    }
}

async fn notify(response: &ControlPayload, conn: &Connection) {
    loop {
        match gatt_server::notify_dfu(response, conn) {
            Ok(()) => return,
            // The previous notification is still queued. The peer waits for every response, so try
            // again.
            Err(NotifyValueError::Raw(RawError::Resources)) => {
                Timer::after(Duration::from_millis(5)).await;
            }
            Err(_) => {
                defmt::error!("Failed to notify DFU response");
                return;
            }
        }
    }
}

struct Updater {
    target: DfuTarget<WRITE_BUFFER_SIZE>,
    dfu: FlashPartition,
    state: FlashPartition,
    image_size: u32,
}

impl Updater {
    fn new(flash: &'static SharedFlash) -> Self {
        let FirmwareUpdaterConfig { dfu, state } = FirmwareUpdaterConfig::from_linkerfile(flash);
        // These are only used to respond to version requests, which aren't supported over BLE
        let fw_info = FirmwareInfo {
            ftype: FirmwareType::Application,
            version: 0,
            addr: 0,
            len: 0,
        };
        let hw_info = HardwareInfo {
            part: 0,
            variant: 0,
            rom_size: 0,
            ram_size: 0,
            rom_page_size: 0,
        };
        Self {
            target: DfuTarget::new(active_region().len() as u32, fw_info, hw_info),
            dfu,
            state,
            image_size: 0,
        }
    }

    async fn is_image_valid(&mut self) -> bool {
        let mut header = [0; vector_table::HEADER_SIZE];
        if self.dfu.read(0, &mut header).await.is_err() {
            return false;
        }
        let start = active_region().start;
        vector_table::is_valid(&header, start..start + self.image_size)
    }

    /// Tell the bootloader to install the received image at the next reset
    async fn mark_updated(&mut self) -> DfuResult {
        if !self.is_image_valid().await {
            defmt::error!("Received image isn't a valid application");
            return DfuResult::InvalidObject;
        }
        let mut buffer: Aligned<A32, [u8; 4]> = Aligned::default();
        let mut state = FirmwareState::new(&mut self.state, &mut *buffer);
        if state.mark_updated().await.is_err() {
            defmt::error!("Failed to mark image as ready to install");
            return DfuResult::OpFailed;
        }
        DfuResult::Success
    }

    async fn process<'a>(&mut self, request: DfuRequest<'a>) -> (DfuResponse<'a>, DfuStatus) {
        if let DfuRequest::Create {
            obj_type: ObjectType::Data,
            obj_size,
        } = request
        {
            // `DfuTarget` needs to receive the image as a single object. Peers split up images that
            // are larger than the maximum object size, so an object of the maximum size might not
            // be the entire image.
            if obj_size >= active_region().len() as u32 {
                defmt::error!("Image is too large");
                let response = DfuResponse::new(request, DfuResult::InsufficientResources);
                return (response, DfuStatus::InProgress);
            }
            self.image_size = obj_size;
        }

        let (response, status) = self.target.process(request, &mut self.dfu).await;
        if status == DfuStatus::InProgress {
            return (response, status);
        }
        match self.mark_updated().await {
            DfuResult::Success => (response, status),
            err => (
                DfuResponse::new(DfuRequest::Execute, err),
                DfuStatus::InProgress,
            ),
        }
    }

    /// Returns true if an update is ready to be installed
    async fn on_message(&mut self, message: &Message, conn: &Connection) -> bool {
        let mut buffer = [0; CONTROL_PAYLOAD_SIZE];
        let (response, status) = match message {
            Message::Control(data) => {
                let Ok((request, _)) = DfuRequest::decode(data) else {
                    defmt::warn!("Invalid DFU request: {=[u8]:X}", data);
                    return false;
                };
                defmt::debug!("DFU request: {}", request);
                if is_bootloader_installed() {
                    self.process(request).await
                } else {
                    defmt::error!("Can't update firmware without bootloader");
                    let response = DfuResponse::new(request, DfuResult::OpNotPermitted);
                    (response, DfuStatus::InProgress)
                }
            }
            Message::Packet(data) => {
                if !is_bootloader_installed() {
                    return false;
                }
                self.process(DfuRequest::Write { data }).await
            }
        };
        let length = response
            .encode(&mut buffer)
            .expect("Response to fit in buffer");
        // A successful write only gets a response if it's time for a packet receipt notification,
        // in which case the header is followed by a checksum.
        const HEADER_SIZE: usize = 3;
        const SUCCESS: u8 = 0x01;
        let is_silent = matches!(message, Message::Packet(_))
            && length == HEADER_SIZE
            && buffer[HEADER_SIZE - 1] == SUCCESS;
        if !is_silent {
            let response = ControlPayload::from_slice(&buffer[..length]).unwrap();
            notify(&response, conn).await;
        }
        status == DfuStatus::DoneReset
    }
}

/// Handle DFU messages until there is a disconnect
///
/// Returns true if a firmware update was received and is ready to be installed by resetting. This
/// must not be dropped before it completes since flash operations can't be cancelled.
pub(super) async fn run(
    conn: &Connection,
    flash: &'static SharedFlash,
    messages: &MessageChannel,
    disconnected: &Signal<NoopRawMutex, ()>,
) -> bool {
    let mut updater = Updater::new(flash);
    loop {
        match select(disconnected.wait(), messages.receive()).await {
            Either::First(()) => return false,
            Either::Second(message) => {
                if updater.on_message(&message, conn).await {
                    break;
                }
            }
        }
    }
    defmt::info!("Firmware update received");
    // Allow queued response time to flush before disconnecting.
    Timer::after(Duration::from_millis(200)).await;
    if conn.disconnect().is_err() {
        defmt::error!("Failed to disconnect");
    }
    true
}
