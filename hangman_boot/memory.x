/* Linker script for the bootloader. See hangman/memory.x for the full memory map. */
MEMORY
{
  /* NOTE K = KiBi = 1024 bytes */
  /* The application. Constants stored in the pages after it, such as the calibration, aren't
  touched by updates. */
  ACTIVE (r) : ORIGIN = 0x1C000, LENGTH = 0x23000
  /* The incoming firmware image. This must be one page larger than ACTIVE. */
  DFU (r) : ORIGIN = 0x40000, LENGTH = 0x24000
  BOOTLOADER_STATE (r) : ORIGIN = 0x79000, LENGTH = 0x1000
  FLASH : ORIGIN = 0x7A000, LENGTH = 0x6000
  /* The MBR reads the bootloader's address from here */
  UICR_BOOTLOADER (r) : ORIGIN = 0x10001014, LENGTH = 0x4
  /* The first 8 bytes are reserved for the MBR */
  /* Artificially constraining RAM to that of the smallest nRF52 chip */
  RAM : ORIGIN = 0x20000000 + 8, LENGTH = 24K - 8
}

__bootloader_active_start = ORIGIN(ACTIVE);
__bootloader_active_end = ORIGIN(ACTIVE) + LENGTH(ACTIVE);
__bootloader_dfu_start = ORIGIN(DFU);
__bootloader_dfu_end = ORIGIN(DFU) + LENGTH(DFU);
__bootloader_state_start = ORIGIN(BOOTLOADER_STATE);
__bootloader_state_end = ORIGIN(BOOTLOADER_STATE) + LENGTH(BOOTLOADER_STATE);
__bootloader_start = ORIGIN(FLASH);

SECTIONS
{
  .uicr_bootloader_start_address :
  {
    KEEP(*(.uicr_bootloader_start_address))
  } > UICR_BOOTLOADER
}
