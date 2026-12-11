# Xiegu G7250 V2.0.1 against V1.0.1: the main board's bootloader and the way back to stock

Static analysis only, 2026-12-11 (openg7250-emu; gate review 48 C1 to C5 applied). Nothing was flashed or run on a radio.
Inputs: `firmware/2026-11-09_Xiegu_G7250_V1.0.1/` and `firmware/2026-12-10_Xiegu_G7250_V2.0.1/` (the update pack
`G7250_UpdatePack_261210001_Release.zip`, sha256 0460d7fd…, and the guide PDF, sha256 6d341949…), decrypted with
the public key and format of `scripts/prepare_firmware.py` (AES-256-ECB over the whole file; every image passes its
vector-table check, load address 0x08020000). FACT = seen in the code or the vendor's guide; HYPOTHESIS = inferred.

## Answers

1. **The .bbf holds the application only.** `G7250_MainUnit_Fw_V2.0.1.bbf` is 444928 bytes, decrypting to an image
   at 0x08020000–0x0808C9FF with its vector table at the start. It has no second vector table and no embedded blob.
   The only reference into 0x08000000–0x0801FFFF is the bootloader-jump routine's read of the bootloader's vectors.
   The pack has no bootloader file. The same holds for V1.0.1 (453152 bytes, 0x08020000–0x0808EA1F). FACT.
2. **Nothing in the V2.0.1 pack's images writes the bootloader or the option bytes** (the bootloaders themselves are
   in no file, so their own behaviour is not covered).
   - Main app, both versions: the flash controller (0x52002000) is touched only by three clock routines that read or
     set the access-control wait states. No flash or option-byte unlock key exists in any of the four images, as a
     literal or as a movw/movt pair. FACT. This search is static: a key computed at run time would not be found.
   - V1.0.1's strings "Found new bootloader", "Erase flash sector 0", "Set RDPLevel", "Option Byte Updated" are
     orphans: no code uses them (FACT); probably functions the linker dropped (HYPOTHESIS). V2.0.1 has none of
     these strings.
   - The control unit's new SYS → BASEBAND UPDATE (V2.0.1 control app, 0x0806aca0–0x0806bbc8) sends the .bbf
     unchanged. It has no address, sector or option-byte field: after its erase request the main board decides
     what is erased. FACT for the control side. What the main board's bootloader erases is not visible: the
     bootloader is in no file.
3. **The way back to stock probably still holds** (PROBABLE: the Control side is FACT; the Main-side conditions a
   and b below are HYPOTHESIS). The route does not use the main application at all.
   - The V2.0.1 control unit puts the main board into its update state itself. FACT:
     - it sets an I/O-expander output and pulses a GPIO line (low 100 ms, then high, 200 ms wait);
     - on the head link it waits for 3 s of line silence, then runs a one-character
       handshake: 'c', expects 'y'; 'r', expects 'g' (the erase, up to 14 × 2 s); 'p', expects 'g';
     - it then expects 0x08 and sends the encrypted .bbf by XMODEM-1K (1029-byte packets, CRC-16 poly 0x1021,
       NAK retry, CAN abort), then EOT and three ESC bytes, and releases the lines.
   - The head link is the Control's USART2 on PD5/PD6, alternate function 7 (V2.0.1 control: pin setup at
     0x080829ae, GPIOD pins 5 and 6, USART2 clock; its de-initialisation at 0x08082ae0; the update's UART handle
     0x24076270 is set to USART2 at 0x0808286c, 460800 baud): the CTRL link of HIS 70. FACT.
   - A head-link command 6 is sent before the update; its answer is ignored. FACT.
   - The main app's own jump to the bootloader (V1.0.1 0x0802200c, V2.0.1 0x080220ac) sits only behind the
     RTC wake-up interrupt, which neither version enables. In practice it is dead code. FACT.
   - So a main board running other firmware from 0x08020000 up should still be reflashable to a stock .bbf from the
     control unit, through the V2.0.1 page or, presumably with the same protocol, the old BootLoader menu item
     (HYPOTHESIS). This holds under four conditions:
     - (a) the GPIO pulse resets the main MCU or holds it in its bootloader (HYPOTHESIS: the schematic or a bench
       probe settles it);
     - (b) the vendor bootloader answers this handshake (HYPOTHESIS; its code is absent);
     - (c) the replacement firmware never writes sector 0, the option bytes or RDP, as our rule already requires;
     - (d) the replacement firmware keeps the CTRL link silent and idle (HIS 70) and does not drive the Main-side
       end of the line the Control pulses (that end is not known: NRST or a boot pin, HYPOTHESIS).
   - Not visible: any validity check the bootloader applies to what is in flash before it takes an update.

## The route itself (V1.0.1 to V2.0.1)

- V1.0.1: the main unit was updated from the control unit's own BOOTLOADER MENU ([BL] + [POWER], item "Baseband
  Board Firmware Update"). The V1.0.1 control application has no baseband updater, so that path lives in the
  control unit's bootloader, which is not in the files either. FACT.
- V2.0.1: the control unit's application does it (SYS → BASEBAND UPDATE: "RESETTING BASEBAND…", "ERASING
  BASEBAND FLASH…", "UPDATE COMPLETE"). The guide says not to use the BootLoader's baseband item "this time"; it does
  not say why (HYPOTHESIS: the item is still there and works). The .ctl still goes through the control unit's
  BootLoader. FACT.

## Open items in this comparison (to follow)

The FPGA bitstream (no separate file in the pack; whether the .bbf or the .ctl carries one), the HIS 80 and HIS 85
bus facts against V2.0.1, and the rest of the V1.0.1 to V2.0.1 differences.
