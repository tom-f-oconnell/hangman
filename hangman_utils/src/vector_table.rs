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

use core::ops::Range;

/// All RAM that could be available on a nRF52
const RAM: Range<u32> = 0x2000_0000..0x2004_0000;

/// Size of the part of the vector table that gets checked
pub const HEADER_SIZE: usize = 8;

/// Check whether the start of a firmware image looks like the vector table of an application that
/// was linked to run from the given region of flash.
///
/// This won't catch everything, but it does catch images that are obviously not meant for us e.g. a
/// SoftDevice or a bootloader.
pub fn is_valid(header: &[u8; HEADER_SIZE], flash: Range<u32>) -> bool {
    let [s0, s1, s2, s3, r0, r1, r2, r3] = *header;
    let initial_sp = u32::from_le_bytes([s0, s1, s2, s3]);
    let reset_vector = u32::from_le_bytes([r0, r1, r2, r3]);

    // The stack is full descending so it can start one past the end of RAM
    let is_sp_valid = initial_sp > RAM.start && initial_sp <= RAM.end && initial_sp % 4 == 0;
    // The lowest bit is always set to indicate Thumb mode
    let is_reset_valid = reset_vector & 1 == 1 && flash.contains(&(reset_vector & !1));
    is_sp_valid && is_reset_valid
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLASH: Range<u32> = 0x1C000..0x2C000;

    fn header(initial_sp: u32, reset_vector: u32) -> [u8; HEADER_SIZE] {
        let mut out = [0; HEADER_SIZE];
        out[..4].copy_from_slice(&initial_sp.to_le_bytes());
        out[4..].copy_from_slice(&reset_vector.to_le_bytes());
        out
    }

    #[test]
    fn valid() {
        assert!(is_valid(&header(0x2000_6000, 0x1C0DD), FLASH));
        assert!(is_valid(&header(0x2004_0000, 0x1C0DD), FLASH));
    }

    #[test]
    fn bad_stack_pointer() {
        assert!(!is_valid(&header(0x2000_0000, 0x1C0DD), FLASH));
        assert!(!is_valid(&header(0x2000_6001, 0x1C0DD), FLASH));
        assert!(!is_valid(&header(0x2004_0004, 0x1C0DD), FLASH));
    }

    #[test]
    fn bad_reset_vector() {
        // Not Thumb
        assert!(!is_valid(&header(0x2000_6000, 0x1C0DC), FLASH));
        // SoftDevice
        assert!(!is_valid(&header(0x2000_6000, 0x01A81), FLASH));
        // Past the end of the image
        assert!(!is_valid(&header(0x2000_6000, 0x2C001), FLASH));
    }

    #[test]
    fn erased() {
        assert!(!is_valid(&[0xFF; HEADER_SIZE], FLASH));
    }
}
