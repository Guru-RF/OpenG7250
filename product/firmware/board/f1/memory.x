/* SPDX-License-Identifier: GPL-3.0-or-later */
/* F1 test image ([HIS] HIS 90 step 4): sector 1, where the vendor bootloader starts an
   application ([HIS] HIS 10), as the boot stage. No image header. RAM as the boot stage's; the
   kept regions at the boot stage's addresses, written only by the A3.6 fault path (stop.rs). */
MEMORY
{
  @FLASH@
  RAM   : ORIGIN = 0x24000000, LENGTH = 128K - 6400
  LOGRING : ORIGIN = 0x2401E700, LENGTH = 6272
  PERSIST : ORIGIN = 0x2401FF80, LENGTH = 128
}

/* Not initialised by the start code. */
SECTIONS
{
  .persist (NOLOAD) : ALIGN(8)
  {
    KEEP(*(.persist .persist.*));
  } > PERSIST
} INSERT AFTER .uninit;
SECTIONS
{
  .logring (NOLOAD) : ALIGN(8)
  {
    KEEP(*(.logring .logring.*));
  } > LOGRING
} INSERT AFTER .persist;
/* Keep the stack limit and heap start in RAM, not after .persist (cortex-m-rt takes `.`). */
_stack_end = ALIGN(__euninit, 4);
__sheap = _stack_end;

/* Fill the alignment gaps after .text and .rodata with 0xFF (one gap-free run of bytes). */
SECTIONS
{
  .pad_text : { BYTE(0xFF); FILL(0xFF); . = ALIGN(32); } > FLASH
} INSERT AFTER .text;
/* The fault path of A3.6 (board/common stop.rs) on whole flash words, as in the boot stage, so
   that check-safe-margin.py bounds it in this image too. Gaps filled with 0xFF. */
SECTIONS
{
  .fault_text : ALIGN(32)
  {
    FILL(0xFF);
    KEEP(*(.text.g7250_fault_pins));
    . = ALIGN(32);
    KEEP(*(.text.g7250_fault_vector_3));
    . = ALIGN(32);
    KEEP(*(.text.g7250_fault_vector_4));
    . = ALIGN(32);
    KEEP(*(.text.g7250_fault_vector_5));
    . = ALIGN(32);
    KEEP(*(.text.g7250_fault_vector_6));
    . = ALIGN(16);
  } > FLASH
} INSERT AFTER .pad_text;
SECTIONS
{
  .pad_rodata : { BYTE(0xFF); FILL(0xFF); . = ALIGN(16); } > FLASH
} INSERT AFTER .rodata;
