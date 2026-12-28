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

//! Bootloader that installs firmware updates received by the application
//!
//! The MBR starts this at every reset if its address is stored in UICR. After swapping images, if
//! needed, it starts the SoftDevice, which in turn starts the application.

#![no_std]
#![no_main]
#![forbid(unsafe_op_in_unsafe_fn)]

#[cfg(all(feature = "nrf52832", feature = "nrf52840"))]
compile_error!("features `nrf52832` and `nrf52840` are mutually exclusive");

#[cfg(all(not(feature = "nrf52832"), not(feature = "nrf52840")))]
compile_error!("one of `nrf52832` and `nrf52840` must be enabled");

use core::cell::RefCell;
use cortex_m_rt::{entry, exception, ExceptionFrame};
use embassy_boot_nrf::{BootLoader, BootLoaderConfig};
use embassy_nrf::{nvmc::Nvmc, Peripherals};
use embassy_sync::blocking_mutex::Mutex;

extern "C" {
    // Defined in memory.x
    static __bootloader_start: u32;
}

/// Tells the MBR where to find the bootloader
#[link_section = ".uicr_bootloader_start_address"]
#[used]
static BOOTLOADER_START_ADDRESS: BootloaderAddress =
    BootloaderAddress(core::ptr::addr_of!(__bootloader_start));

#[repr(transparent)]
struct BootloaderAddress(*const u32);
// SAFETY: the pointer is never dereferenced
unsafe impl Sync for BootloaderAddress {}

#[entry]
fn main() -> ! {
    // Skip `embassy_nrf::init` because it starts the low-frequency clock, and the application
    // wouldn't be able to change its source afterwards.
    // SAFETY: this is the only place where peripherals are used
    let p = unsafe { Peripherals::steal() };
    let flash = Mutex::new(RefCell::new(Nvmc::new(p.NVMC)));
    let config = BootLoaderConfig::from_linkerfile_blocking(&flash);
    let active_start = config.active.offset();
    let bootloader: BootLoader = BootLoader::prepare(config);
    // SAFETY: the SoftDevice and application are programmed at their expected locations
    unsafe { bootloader.load(active_start) }
}

#[exception]
unsafe fn HardFault(_: &ExceptionFrame) -> ! {
    cortex_m::peripheral::SCB::sys_reset();
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // An interrupted swap will be resumed after the reset
    cortex_m::peripheral::SCB::sys_reset();
}
