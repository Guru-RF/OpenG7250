// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The F1 test image's report lines ([HIS] HIS 90 step 4, rows F1-Q3/F1-Q4; board/f1). The test
//! image holds the safe state of HIS 85 (PH9 high from reset), touches no other pin than the
//! debug console's TX (USART1 on PB6), and reports on that console what the vendor bootloader
//! left (VTOR and PRIMASK saved right after the safe state, the rest read before anything it
//! reports is changed), then that it runs, once a second, with a RAM counter for SWD.
//! The lines are built here, so that a host test fixes them.

use core::fmt;

/// What the previous stage left, read before anything it reports is changed (F1-Q3, F1-Q4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Start {
    pub pwr_cr3: u32,
    pub rcc_cr: u32,
    pub rcc_cfgr: u32,
    pub rcc_csr: u32,
    /// The reset flags, read only (not cleared: the drill restores stock after this image).
    pub rcc_rsr: u32,
    pub iwdg_pr: u32,
    pub iwdg_rlr: u32,
    /// VTOR as the previous stage left it: the F1 image does not let the reset handler set it
    /// (no `set-vtor`); `__pre_init` saves it right after the safe state, then sets its own.
    pub vtor: u32,
    /// PRIMASK = 1: interrupts masked (saved with VTOR, before `__pre_init` masks them).
    pub primask: bool,
    pub ccr: u32,
    pub nvic_iser: [u32; 8],
}

/// The banner: which image this is and what it does, with the source revision.
pub struct Banner<'a>(pub &'a str);

impl fmt::Display for Banner<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "OpenG7250 F1 test image rev {} (HIS 90 step 4): safe state of HIS 85, PH9 high, USART1 TX only; no other pin",
            self.0
        )
    }
}

/// The start-state lines, three, each ending in a line break.
pub struct StartLines<'a>(pub &'a Start);

impl fmt::Display for StartLines<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.0;
        writeln!(
            f,
            "f1: start PWR_CR3={:#010x} RCC_CR={:#010x} RCC_CFGR={:#010x} RCC_CSR={:#010x} RCC_RSR={:#010x}",
            s.pwr_cr3, s.rcc_cr, s.rcc_cfgr, s.rcc_csr, s.rcc_rsr
        )?;
        writeln!(
            f,
            "f1: start VTOR={:#010x} PRIMASK={} CCR={:#010x} (I-cache {}, D-cache {}) IWDG PR={:#x} RLR={:#x} LSI {}",
            s.vtor,
            s.primask as u8,
            s.ccr,
            on_off(s.ccr & (1 << 17) != 0),
            on_off(s.ccr & (1 << 16) != 0),
            s.iwdg_pr,
            s.iwdg_rlr,
            on_off(s.rcc_csr & 1 != 0)
        )?;
        let n = &s.nvic_iser;
        writeln!(
            f,
            "f1: start NVIC_ISER={:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x}",
            n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7]
        )
    }
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

/// Where the counter is, for a read over SWD.
pub struct Counter(pub u32);

impl fmt::Display for Counter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "f1: counter at {:#010x} (u32, +1 a second; readable over SWD)", self.0)
    }
}

/// Once a second: the count, and whether the safe state still holds (re-applied if not).
pub struct Alive {
    pub n: u32,
    pub safe: bool,
}

impl fmt::Display for Alive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "f1: alive {} safe state {}", self.n, if self.safe { "held" } else { "NOT held, applied again" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_lines_his_90_step_4() {
        assert_eq!(
            Banner("1a2b3c4d5e").to_string(),
            "OpenG7250 F1 test image rev 1a2b3c4d5e (HIS 90 step 4): safe state of HIS 85, PH9 high, USART1 TX only; no other pin"
        );
        // Format only: these values show how each field is printed; they are no hardware fact
        // and no expected reading (gate review 21 N2).
        let s = Start {
            pwr_cr3: 0x0000_0046,
            rcc_cr: 0x0300_0025,
            rcc_cfgr: 0,
            rcc_csr: 1,
            rcc_rsr: 0x00fe_0000,
            iwdg_pr: 4,
            iwdg_rlr: 0xfff,
            vtor: 0x0802_0000,
            primask: true,
            ccr: (1 << 17) | 0x200,
            nvic_iser: [0x8000_0000, 1, 0, 0, 0, 0, 0, 0x10],
        };
        assert_eq!(
            StartLines(&s).to_string(),
            "f1: start PWR_CR3=0x00000046 RCC_CR=0x03000025 RCC_CFGR=0x00000000 RCC_CSR=0x00000001 RCC_RSR=0x00fe0000\n\
             f1: start VTOR=0x08020000 PRIMASK=1 CCR=0x00020200 (I-cache on, D-cache off) IWDG PR=0x4 RLR=0xfff LSI on\n\
             f1: start NVIC_ISER=80000000 00000001 00000000 00000000 00000000 00000000 00000000 00000010\n"
        );
        assert_eq!(Counter(0x2400_0010).to_string(), "f1: counter at 0x24000010 (u32, +1 a second; readable over SWD)");
        assert_eq!(Alive { n: 7, safe: true }.to_string(), "f1: alive 7 safe state held");
        assert_eq!(Alive { n: 8, safe: false }.to_string(), "f1: alive 8 safe state NOT held, applied again");
        // No line carries the test-build mark of check-no-test-text.py.
        for l in [Banner("x").to_string(), StartLines(&s).to_string(), Alive { n: 0, safe: true }.to_string()] {
            assert!(!l.contains("TEST "), "{l}");
        }
    }

    #[test]
    fn the_image_sits_at_0x08020000_and_keeps_out_of_the_kept_ram() {
        // HIS 90 step 4: written from 0x08020000, only the sectors it needs (sector 1, the boot
        // stage's range); its RAM stays below the log ring and the persist block, which it
        // places where the boot stage does (the A3.6 fault path writes there; nothing else).
        let x = include_str!("../../../board/f1/memory.x");
        assert!(x.contains("@FLASH@"), "the FLASH region from g7250_layout::BOOT_STAGE (build.rs)");
        let boot = include_str!("../../../board/boot/memory.x");
        for l in [
            "RAM   : ORIGIN = 0x24000000, LENGTH = 128K - 6400",
            "LOGRING : ORIGIN = 0x2401E700, LENGTH = 6272",
            "PERSIST : ORIGIN = 0x2401FF80, LENGTH = 128",
        ] {
            assert!(x.contains(l) && boot.contains(l), "{l}");
        }
        assert!(!x.contains(".image_header"), "no image header: not an image the boot stage or the update path takes");
        let build = include_str!("../../../board/f1/build.rs");
        assert!(build.contains("g7250_layout::BOOT_STAGE"), "{build}");
        // The image does not let cortex-m-rt set VTOR before main (VTOR read as left).
        let toml = include_str!("../../../board/f1/Cargo.toml");
        assert!(toml.contains(r#"cortex-m-rt = { version = "0.7.7", features = ["set-sp"] }"#), "{toml}");
        assert!(!toml.lines().filter(|l| !l.trim_start().starts_with('#')).any(|l| l.contains("set-vtor")), "{toml}");
    }
}
