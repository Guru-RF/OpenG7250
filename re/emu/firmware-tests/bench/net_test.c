/* Network + safe-state scaffold for the product runner (own test scaffolding,
 * not product code). From his/40 (CH394 on SPI6: SCK PG13, MISO PG12, MOSI
 * PG14, CS# PG15, RST# PB5), his/85 (safe-state pins), the W5500 datasheet
 * register map and ST RM0468 (SPI). Sets the RF safe state, brings up the
 * Ethernet controller at 192.168.73.10/24 and echoes every UDP datagram on
 * port 1024 back to its sender. Runs until the emulator stops. */
#include "bench.h"

#define GPIO(p) (0x58020000u + 0x400u * (p))
#define MODER(p) REG(GPIO(p) + 0x00)
#define BSRR(p)  REG(GPIO(p) + 0x18)
enum { A, B, C, D, E, F, G, H };

static void out_pin(int port, int pin, int level)
{
    MODER(port) = (MODER(port) & ~(3u << (2 * pin))) | (1u << (2 * pin));
    BSRR(port) = level ? (1u << pin) : (1u << (pin + 16));
}

#define SPI2 0x40003800u
#define T_CR1  REG(SPI2 + 0x00)
#define T_CFG1 REG(SPI2 + 0x08)
#define T_CFG2 REG(SPI2 + 0x0C)
#define T_SR   REG(SPI2 + 0x14)
#define T_TXDR (*(volatile uint8_t *)(SPI2 + 0x20))
#define T_RXDR (*(volatile uint8_t *)(SPI2 + 0x30))

/* one word to the bias DAC on SPI2 (T-EMU-72), latched by a PB12 rising edge. As fw's driver (T-EMU-84, pa_dac.fail):
 * before each byte the status is read until there is room, and an error flag (MODF, bit 9) ends the write with 1, the
 * rest of the word not written and the latch not pulsed; lax 1 writes on and pulses the latch anyway (a driver that
 * ignores the error). 0 when the word went. */
#define T_IFCR REG(SPI2 + 0x18)
static uint32_t dac_word_x(uint8_t hi, uint8_t lo, int lax)
{
    uint32_t err = 0;
    if(!(T_CR1 & 1u))
    {
        T_CFG1 = 7u | (3u << 28);
        T_CFG2 = (1u << 22) | (1u << 26);
        T_CR1 = (1u << 12) | 1u;
        T_CR1 |= 1u << 9;
    }
    out_pin(B, 12, 0);
    for(int i = 0; i < 2; i++)
    {
        uint32_t sr = 0;
        for(int n = 0; n < 100000; n++) { sr = T_SR; if(sr & ((1u << 1) | (1u << 9))) break; }
        if(sr & (1u << 9)) { err = 1; if(!lax) return err; }
        T_TXDR = i ? lo : hi;
        for(int n = 0; n < 100000 && !(T_SR & (1u << 0)); n++) {}
        (void)T_RXDR;
    }
    out_pin(B, 12, 1);
    return err;
}
static void dac_word(uint8_t hi, uint8_t lo) { (void)dac_word_x(hi, lo, 0); }

#define SPI1 0x40013000u
#define A_CR1  REG(SPI1 + 0x00)
#define A_CFG1 REG(SPI1 + 0x08)
#define A_CFG2 REG(SPI1 + 0x0C)
#define A_SR   REG(SPI1 + 0x14)
#define A_TXDR (*(volatile uint8_t *)(SPI1 + 0x20))
#define A_RXDR (*(volatile uint8_t *)(SPI1 + 0x30))

/* one chain A frame on SPI1 (T-EMU-73), latched by a PA11 rising edge */
static void chain_a(uint8_t v)
{
    if(!(A_CR1 & 1u))
    {
        A_CFG1 = 7u | (3u << 28);
        A_CFG2 = (1u << 22) | (1u << 26);
        A_CR1 = (1u << 12) | 1u;
        A_CR1 |= 1u << 9;
    }
    out_pin(A, 11, 0);
    for(int n = 0; n < 100000 && !(A_SR & (1u << 1)); n++) {}
    A_TXDR = v;
    for(int n = 0; n < 100000 && !(A_SR & (1u << 0)); n++) {}
    (void)A_RXDR;
    out_pin(A, 11, 1);
}

#define SPI6 0x58001400u
#define S_CR1  REG(SPI6 + 0x00)
#define S_CFG1 REG(SPI6 + 0x08)
#define S_CFG2 REG(SPI6 + 0x0C)
#define S_SR   REG(SPI6 + 0x14)
#define S_TXDR (*(volatile uint8_t *)(SPI6 + 0x20))
#define S_RXDR (*(volatile uint8_t *)(SPI6 + 0x30))

static uint8_t xfer(uint8_t b)
{
    for(int n = 0; n < 100000 && !(S_SR & (1u << 1)); n++) {}   /* TXP */
    S_TXDR = b;
    for(int n = 0; n < 100000 && !(S_SR & (1u << 0)); n++) {}   /* RXP */
    return S_RXDR;
}

static void cs(int level) { BSRR(G) = level ? (1u << 15) : (1u << 31); }

static void wr(uint16_t addr, uint8_t bsb, const uint8_t *d, int n)
{
    cs(0);
    xfer(addr >> 8); xfer((uint8_t)addr); xfer((uint8_t)((bsb << 3) | 4));
    for(int i = 0; i < n; i++) xfer(d[i]);
    cs(1);
}

static void rd(uint16_t addr, uint8_t bsb, uint8_t *d, int n)
{
    cs(0);
    xfer(addr >> 8); xfer((uint8_t)addr); xfer((uint8_t)(bsb << 3));
    for(int i = 0; i < n; i++) d[i] = xfer(0);
    cs(1);
}

static void wr8(uint16_t a, uint8_t bsb, uint8_t v) { wr(a, bsb, &v, 1); }
static uint8_t rd8(uint16_t a, uint8_t bsb) { uint8_t v; rd(a, bsb, &v, 1); return v; }
static uint16_t rd16(uint16_t a, uint8_t bsb) { uint8_t v[2]; rd(a, bsb, v, 2); return (uint16_t)((v[0] << 8) | v[1]); }
static void wr16(uint16_t a, uint8_t bsb, uint16_t v) { uint8_t b[2] = { (uint8_t)(v >> 8), (uint8_t)v }; wr(a, bsb, b, 2); }

/* Commands in a datagram that starts with 'F' (runner self-test T-EMU-23); the reply is the
 * same first two bytes and then big-endian words:
 *   FE        erase sector 7                        -> SR1, word at 0x080E0000
 *   FP n      program the n-th 32-byte word of it   -> SR1, first word read back
 *   FP n h    as FP, with PG set for about h x 10 ms before the word's writes (T-EMU-27: flash.fill refused
 *             while the image programs)
 *   FW        start the watchdog (0.5 s, not fed)   -> 0
 *   Fx        arm edge interrupts on PH3 to PH6 (both edges)    -> EXTICR2, C1IMR1
 *   Fy        their edge counts                                  -> PH3 | PH4 << 16, PH6 | PH5 << 16
 *   Fp v      write PWR_CR3 = v (the first write locks the supply configuration) -> CR3 before, CR3 after
            (lower case: every capital letter is taken)
 *   FR        RCC_RSR, then RMVF                    -> RSR
 *   FM        0x2401E700 and 0x2401FFFC, then a marker is written to both -> the two old words
 *   FX        software reset (no reply)
 *   FQ n      program words n and n + 1 back to back -> SR1, first word of n + 1
 *   FD n      clear the error flags, read the n-th word -> SR1, word
 *   FB n o    clear the error flags, read the byte at offset o of the n-th word -> SR1, byte
 *   FC        erase sector 7 with interrupts masked, polling from RAM: the length by the DWT cycle
 *             counter, TIM5 (32 bits, 1 MHz) and TIM12 (16 bits, 1 MHz, unwrapped in the loop)
 *             -> SR1, cycles, TIM5 us, TIM12 us, worst |cycles / 64 - TIM5| us, polls
 *   FV        the figures of an FC that a reset ended (RAM is kept) -> as FC
 *   FL n      write a log ring entry n as the product's ring lays it out (ring at 0x2401E700) -> 0
 *   FK n      read it back -> its word 0 (low), its first text word (low)
 *   FG n      program word n + 1, then read word n at once, and again some us later
 *             -> SR1 after the first read, SR1 after the second
 *   FS        word 9 and SR1 as the very first code of this start read them -> word, SR1
 *   FH n      TIM2's interrupt (exception 44) pended; its handler spins about n ms -> 0
 *   FN n      as FH, with FAULTMASK set while the handler spins -> 0
 *   FN n t    (a third byte 't') FAULTMASK set while thread-mode code spins about n ms, not in a handler
 *             (T-EMU-29: cpu.fault in mode thread waits it out) -> 0
 *   FI a b c d  the chip's source address (SIPR) set to a.b.c.d; the reply goes out from it -> 0
 *   FO m      socket 1 opened as UDP 1024 (the command socket from then on), then socket 0 opened in
 *             MACRAW with Sn_MR 0x04 | (m & 0xF0) -> Sn_SR of socket 0, Sn_SR of socket 1
 *   FA k      a MACRAW frame sent on socket 0 to the broadcast MAC: k 0 an ARP probe for 169.254.1.2,
 *             1 an ARP announcement of SIPR, 2 a 60-byte frame of ethertype 0x88B5 -> SEND_OK, length
 *   FY        one MACRAW frame read from socket 0 (none: zeros) -> RX_RSR before, the 2-byte length
 *             header, ethertype << 16 | ARP op, ARP sender IP
 *   FZ        IR (0x15), then its bit 7 (CONFLICT) cleared -> IR before, IR after
 *   Fk a      the 32-bit word at address a (four bytes, big-endian) -> the word (T-EMU-85: the emulator identity
 *             and the RF off word, PWR offsets 0x3FC and 0x3F8)
 *   Fs n r t  socket n's Sn_RXBUF_SIZE = r and Sn_TXBUF_SIZE = t, two single writes (T-EMU-74: sock.log
 *             writes) -> 0
 *   Fg p n l  pin n of port p (0 = A) driven as an output at level l (T-EMU-73: rf.log) -> 0
 *   Fa v      one chain A frame: byte v on SPI1, then a PA11 rising edge (T-EMU-73: rf.log) -> 0
 *   Fc text   the text (printable bytes, at most 120) written to the console as one line (T-EMU-77: rf.log
 *             standby from a console line) -> 0
 *   Fb c h l  one bias DAC word on SPI2 (channel c, value h << 8 | l, the BU2506FV word: bit-reversed channel
 *             << 2 | value bits 9..8, then bits 7..0), latched by a PB12 rising edge (T-EMU-72: dac.force hold);
 *             an optional 4th byte bit 0: lax (write on and latch after a status error, T-EMU-84)
 *             -> the two bytes sent, then 1 if a status error (MODF) ended or marked the write, else 0
 *   Fm        SPI2's MODF cleared through its flag clear bit -> the status before, the status after
 *   Fq        IR (0x15), UIPR (0x28..0x2B), UPORTR (0x2C..0x2D), then IR bit 6 (UNREACH) cleared
 *             (T-EMU-71: icmp.unreach) -> IR before, UIPR, UPORTR, IR after
 *   FU        UsageFault enabled (SHCSR USGFAULTENA) -> SHCSR
 *   FU b      BusFault enabled (SHCSR BUSFAULTENA) -> SHCSR
 *   FU r n    the store's protected read (fw 57aaf42): CCR BFHFNMIGN set, FAULTMASK set, SR1's errors and CFSR
 *             cleared, the n-th word read, then SR1 and CFSR read while FAULTMASK still holds; FAULTMASK cleared
 *             -> SR1, CFSR, the word, the kept-fault count
 *   FF        the kept record of the last fault (the handler keeps it, then resets by SYSRESETREQ)
 *             -> count, CFSR, HFSR, IPSR at entry, stacked PC, stacked IPSR, EXC_RETURN, the fault's mark, BFAR,
 *             the kept word (WORD8, below) low and high as the handler found it
 *   Fw m l h  WORD8 = h << 32 | l (l, h four bytes each, big-endian): m bit 0 clear one STRD, set two STRs (low,
 *             then high); m bit 1 set: WORD8B instead (T-EMU-78: cpu.fault on_write; T-EMU-79: ram.cut)
 *             -> the word's low, high before the write
 *   Fr        WORD8 -> low, high, its address, the number of starts, WORD8B low, high, its address
 *   Fu n      n TIM7 interrupts waited for in WFI; CYCCNT and TIM6 read twice in each handler (T-EMU-96)
 *   Fv c      one ADC1 conversion of channel c at 12 bit, software start, EOC polled for at most about 2 ms
 *             (T-EMU-94: adc.stall); on no EOC, ADSTP and its end awaited -> 0 done or 1 no EOC, DR, ISR, ADSTART
 *             before the stop (1 while held), ADSTART after it
 *   Fd r e    the FPGA bus (his/80): a 0x01 frame with rate index r (byte 18 bits 7:6; the other bytes 0), then DRDY on EXTI10 and
 *             the RX I/Q blocks of every e-th DRDY read (8 >> r samples each), three blocks (T-EMU-82: rx.signal; in its
 *             own list, as the main list checks that net_test never drives the FPGA bus)
 *             -> blocks read, samples a block, then each block's I values, then the first block's first Q
 * WORD8: 8 bytes of kept RAM at 0x2401F100 that every start clears first (one STRD of 0, in early_hook, as a
 * product's boot stage clears its commanded-reset word); the starts are counted at 0x2401F108. WORD8B: 8 bytes of kept
 * RAM at 0x2401F110 that no start writes.
 * Except FC the code runs from flash: an erase stalls it until the erase ends. */
#define FLASHC 0x52002000u
#define F_KEYR REG(FLASHC + 0x004)
#define F_CR   REG(FLASHC + 0x00C)
#define F_SR   REG(FLASHC + 0x010)
#define F_CCR  REG(FLASHC + 0x014)
#define F_ERRS (0x1FEu << 16)
#define S7     0x080E0000u
#define W32(a) (*(volatile uint32_t *)(a))

static void put_be(uint8_t *d, uint32_t v) { d[0] = (uint8_t)(v >> 24); d[1] = (uint8_t)(v >> 16); d[2] = (uint8_t)(v >> 8); d[3] = (uint8_t)v; }

static uint32_t flash_wait(void)
{
    while(F_SR & 7u) {}                   /* BSY, WBNE, QW */
    return F_SR;
}

#define KEEP(i) W32(0x2401F000u + 4u * (i))
#define T5(o)  REG(0x40000C00u + (o))
#define T12(o) REG(0x40001800u + (o))
#define CYCCNT REG(0xE0001004u)
#define T6(o) REG(0x40001000u + (o))
#define T7(o) REG(0x40001400u + (o))

/* Fu n (T-EMU-96, 2026-12-30): n TIM7 one-pulse update interrupts about 150 us apart, the core waiting in WFI for
 * each; the handler reads CYCCNT and TIM6 (free-running at the timer kernel clock) twice around a short loop, and once
 * more at its end. On the chip both move between the two reads and never go back from one handler to the next; a
 * model whose core time stands still after an idle wait reads them equal, one that steps back at a sync reads less. */
/* Two timers, one core time (2026-12-30, hds24 at e0851993: each timer instance kept its own sync point state, and
 * after an idle wait TIM6 and TIM2 gave two core times): the handler also reads TIM2 (free-running, 32 bit, the same
 * kernel clock as TIM6) right after each TIM6 read; on the chip TIM2 minus TIM6 (low 16 bits) stays the same from
 * read to read and handler to handler, within the few cycles between the two reads. */
#define T2(o) REG(0x40000000u + (o))
static volatile uint32_t fu_c0, fu_c1, fu_t0, fu_t1, fu_r0, fu_r1, fu_hit;
void TIM7_IRQHandler(void)
{
    uint32_t c0 = CYCCNT, t0 = T6(0x24), r0 = T2(0x24);
    for(volatile int i = 0; i < 20; i++) {}
    uint32_t c1 = CYCCNT, t1 = T6(0x24), r1 = T2(0x24);
    T7(0x10) = 0;
    fu_c0 = c0; fu_c1 = c1; fu_t0 = t0; fu_t1 = t1; fu_r0 = r0; fu_r1 = r1; fu_hit = 1;
}

/* the first code of a start: a read of word 9 of sector 7 (a torn word of a power cut) */
#define WORD8 0x2401F100u
#define WORD8B 0x2401F110u
void early_hook(void)
{
    KEEP(8) = W32(S7 + 32u * 9u);
    KEEP(9) = F_SR;
    /* the boot stage's clear of WORD8 (T-EMU-78): one STRD of 0, first thing after the reads above */
    __asm volatile ("movs r2, #0\n movs r3, #0\n strd r2, r3, [%0]\n" : : "r"(WORD8) : "r2", "r3", "memory");
    W32(WORD8 + 8u) = W32(WORD8 + 8u) + 1u;
}

static void timers_on(void)
{
    RCC_APB1LENR |= (1u << 3) | (1u << 6);              /* TIM5EN, TIM12EN */
    T5(0x00) = 0; T12(0x00) = 0;
    T5(0x28) = 63; T5(0x2C) = 0xFFFFFFFFu; T5(0x14) = 1; T5(0x10) = 0;
    T12(0x28) = 63; T12(0x2C) = 0xFFFFu; T12(0x14) = 1; T12(0x10) = 0;
    T5(0x00) = 1; T12(0x00) = 1;
    REG(0xE000EDFCu) |= 1u << 24;                       /* DEMCR TRCENA */
    REG(0xE0001FB0u) = 0xC5ACCE55u;                     /* DWT_LAR */
    REG(0xE0001000u) |= 1u;
}

/* runs from RAM (.data): no fetch from the bank during the erase */
__attribute__((section(".data.ramfunc"), noinline, long_call, used))
static void erase_masked(void)
{
    uint32_t c0, t0, l12, u12 = 0, worst = 0, n = 0;
    __asm volatile ("cpsid i");
    F_CR = (1u << 2) | (3u << 4) | (7u << 8);
    c0 = CYCCNT; t0 = T5(0x24); l12 = T12(0x24);
    F_CR |= 1u << 7;
    do
    {
        uint32_t c = CYCCNT - c0, t = T5(0x24) - t0, m = T12(0x24);
        uint32_t us = c / 64u, d = us > t ? us - t : t - us;
        u12 += (m - l12) & 0xFFFFu; l12 = m;
        if(d > worst) worst = d;
        n++;
        KEEP(1) = c; KEEP(2) = t; KEEP(3) = u12; KEEP(4) = worst; KEEP(5) = n;
    } while(F_SR & 7u);
    KEEP(0) = F_SR;
    F_CR = 0;
    __asm volatile ("cpsie i");
}

/* runner self-test T-EMU-29 (cpu.fault): HardFault and UsageFault keep the frame in KEEP(16..23) */
void fault_keep(uint32_t *frame, uint32_t ipsr, uint32_t exc_return)
{
    KEEP(16) = KEEP(16) + 1;
    KEEP(17) = REG(0xE000ED28u); KEEP(18) = REG(0xE000ED2Cu); KEEP(19) = ipsr;
    KEEP(20) = frame[6]; KEEP(21) = frame[7] & 0x1FFu; KEEP(22) = exc_return; KEEP(23) = 0xFA0170FFu;
    KEEP(24) = REG(0xE000ED38u);          // BFAR
    KEEP(25) = W32(WORD8); KEEP(26) = W32(WORD8 + 4u);
    puts_("FAULT kept, reset\r\n");
    REG(0xE000ED0Cu) = 0x05FA0004u;       /* SYSRESETREQ */
    for(;;) {}
}
__attribute__((naked)) void hardfault_handler(void)
{
    __asm volatile ("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n mrs r1, ipsr\n mov r2, lr\n b fault_keep\n");
}
__attribute__((naked)) void busfault_handler(void)
{
    __asm volatile ("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n mrs r1, ipsr\n mov r2, lr\n b fault_keep\n");
}
__attribute__((naked)) void usagefault_handler(void)
{
    __asm volatile ("tst lr, #4\n ite eq\n mrseq r0, msp\n mrsne r0, psp\n mrs r1, ipsr\n mov r2, lr\n b fault_keep\n");
}

static volatile uint32_t spin_ms, spin_fm;
void TIM2_IRQHandler(void)
{
    REG(0xE000E180u) = 1u << 28;          /* ICER0: once */
    if(spin_fm) __asm volatile ("cpsid f");   // FN: FAULTMASK set while it spins (T-EMU-35)
    for(volatile uint32_t k = 0; k < spin_ms * 6400u; k++) {}
    if(spin_fm) __asm volatile ("cpsie f");
}

static uint8_t us;                        // the UDP command socket: 0, or 1 after FO (0 again after FJ)

/* the FPGA bus for Fd (his/80: D0-D7 = PE0-PE7, CMD = PE8, STB = PE9, DRDY = PE10; own test scaffolding as fpga_test.c) */
#define GPIOE_B 0x58021000u
#define FE_MODER REG(GPIOE_B + 0x00)
#define FE_IDR   REG(GPIOE_B + 0x10)
#define FE_BSRR  REG(GPIOE_B + 0x18)
#define F_CMD (1u << 8)
#define F_STB (1u << 9)
static void fb_out(void) { FE_MODER = (FE_MODER & ~0xFFFFu) | 0x5555u; }
static void fb_in(void)  { FE_MODER &= ~0xFFFFu; }
static void fb_command(uint8_t c) { fb_out(); FE_BSRR = (0xFFu << 16) | c | F_CMD; FE_BSRR = F_STB; FE_BSRR = (F_STB | F_CMD) << 16; }
static void fb_write(uint8_t d) { fb_out(); FE_BSRR = (0xFFu << 16) | d; FE_BSRR = F_STB; FE_BSRR = F_STB << 16; }
static uint8_t fb_read(void) { fb_in(); FE_BSRR = F_STB; uint8_t d = (uint8_t)(FE_IDR & 0xFF); FE_BSRR = F_STB << 16; return d; }
static volatile uint32_t fd_every, fd_cnt, fd_blocks, fd_k;
static volatile uint32_t fd_i[3][8], fd_q0;
void EXTI15_10_IRQHandler(void)
{
    if(!(REG(0x58000088u) & (1u << 10))) return;
    REG(0x58000088u) = 1u << 10;
    fd_cnt++;
    if(fd_every == 0 || fd_blocks >= 3 || fd_cnt % fd_every != 0) return;
    fb_command(0x04);
    for(uint32_t j = 0; j < fd_k; j++)
    {
        uint8_t b[6];
        for(int i = 0; i < 6; i++) b[i] = fb_read();
        fd_i[fd_blocks][j] = (uint32_t)b[0] << 16 | (uint32_t)b[1] << 8 | b[2];
        if(fd_blocks == 0 && j == 0) fd_q0 = (uint32_t)b[3] << 16 | (uint32_t)b[4] << 8 | b[5];
    }
    fd_blocks++;
}

/* edge interrupts on port H lines 3 to 6 (the key contacts PH3 and PH4, the power key PH5, PTT PH6), as a firmware
 * routes them: SYSCFG EXTICR to port H, rising and falling edges, unmasked for the core, the NVIC lines enabled
 * (RM0468 EXTI and SYSCFG; own test scaffolding) */
static volatile uint32_t ext_cnt[16];
static void ext_take(uint32_t first, uint32_t last)
{
    uint32_t p = REG(0x58000088u);
    for(uint32_t l = first; l <= last; l++) if(p & (1u << l)) { ext_cnt[l]++; REG(0x58000088u) = 1u << l; }
}
void EXTI3_IRQHandler(void) { ext_take(3, 3); }
void EXTI4_IRQHandler(void) { ext_take(4, 4); }
void EXTI9_5_IRQHandler(void) { ext_take(5, 9); }
static void ext_arm(void)
{
    REG(0x580244F4u) |= 1u << 1;                                   /* RCC APB4ENR: SYSCFG clock */
    REG(0x58000408u) = (REG(0x58000408u) & ~(0xFu << 12)) | (7u << 12);                 /* EXTICR1: line 3 port H */
    REG(0x5800040Cu) = (REG(0x5800040Cu) & ~0xFFFu) | (7u << 0) | (7u << 4) | (7u << 8);  /* EXTICR2: lines 4-6 port H */
    REG(0x58000000u) |= 0x78u; REG(0x58000004u) |= 0x78u;           /* RTSR1, FTSR1: lines 3-6 both edges */
    REG(0x58000088u) = 0x78u;                                       /* C1PR1: clear */
    REG(0x58000080u) |= 0x78u;                                      /* C1IMR1: unmask lines 3-6 */
    REG(0xE000E100u) = (1u << 9) | (1u << 10) | (1u << 23);         /* NVIC ISER0: EXTI3, EXTI4, EXTI9_5 */
    for(int i = 0; i < 16; i++) ext_cnt[i] = 0;
}

static uint32_t get_be(const uint8_t *d) { return (uint32_t)d[0] << 24 | (uint32_t)d[1] << 16 | (uint32_t)d[2] << 8 | d[3]; }

static uint16_t command(uint8_t *d, uint16_t len)
{
    if(d[1] == 'v' && len >= 3)
    {
        /* own test scaffolding (RM0468 ADC1, as adc_test.c): power-up once, one conversion, EOC polled */
        RCC_AHB1ENR |= 1u << 5;
        if(!(REG(0x40022008u) & 1u))
        {
            REG(0x40022008u) = 0;
            REG(0x40022008u) = 1u << 28;
            REG(0x40022000u) = 1u;
            REG(0x40022008u) = (1u << 28) | 1u;
            for(int n = 0; n < 200000 && !(REG(0x40022000u) & 1u); n++) {}
        }
        uint32_t c = d[2] & 0x1Fu;
        REG(0x4002201Cu) |= 1u << c;
        REG(0x4002200Cu) = 2u << 2;
        REG(0x40022030u) = c << 6;
        REG(0x40022000u) = 0x7FFu;
        REG(0x40022008u) = (1u << 28) | 1u | (1u << 2);
        uint32_t done = 0;
        for(int n = 0; n < 40000; n++) if(REG(0x40022000u) & (1u << 2)) { done = 1; break; }
        uint32_t isr = REG(0x40022000u), st0 = (REG(0x40022008u) >> 2) & 1u, dr = REG(0x40022040u);
        if(!done)
        {
            REG(0x40022008u) = (1u << 28) | 1u | (1u << 4);
            for(int n = 0; n < 40000 && (REG(0x40022008u) & (1u << 2)); n++) {}
        }
        put_be(&d[2], done ? 0u : 1u); put_be(&d[6], dr); put_be(&d[10], isr); put_be(&d[14], st0);
        put_be(&d[18], (REG(0x40022008u) >> 2) & 1u);
        return 22;
    }
    if(d[1] == 'u' && len >= 3)
    {
        /* own test scaffolding (RM0468 basic timers TIM6 and TIM7, the DWT cycle counter) */
        uint32_t n = d[2] ? d[2] : 20u, i, zc = 0, zt = 0, dcmin = 0xFFFFFFFFu, dcmax = 0, dtmin = 0xFFFFFFFFu, dtmax = 0;
        uint32_t wakes = 0, back = 0, prev = 0;
        uint32_t o0 = 0, nv = 0;
        int32_t dvmin = 0x7FFFFFFF, dvmax = -0x7FFFFFFF;
        if(n > 50u) n = 50u;
        REG(0xE000EDFCu) |= 1u << 24;                       /* DEMCR TRCENA */
        REG(0xE0001FB0u) = 0xC5ACCE55u;                     /* DWT_LAR */
        REG(0xE0001000u) |= 1u;                             /* CYCCNTENA */
        RCC_APB1LENR |= 1u | (1u << 4) | (1u << 5);         /* TIM2EN, TIM6EN, TIM7EN */
        T6(0x00) = 0; T6(0x28) = 0; T6(0x2C) = 0xFFFFu; T6(0x14) = 1; T6(0x10) = 0; T6(0x00) = 1;
        T2(0x00) = 0; T2(0x28) = 0; T2(0x2C) = 0xFFFFFFFFu; T2(0x14) = 1; T2(0x10) = 0; T2(0x00) = 1;
        nvic_enable(55);
        irq_on();
        for(i = 0; i < n; i++)
        {
            fu_hit = 0;
            T7(0x00) = 0; T7(0x0C) = 0;                     /* no interrupt from the UG below */
            T7(0x28) = 63; T7(0x2C) = 149; T7(0x14) = 1; T7(0x10) = 0; T7(0x0C) = 1;
            T7(0x00) = (1u << 3) | 1u;                      /* OPM, CEN */
            for(uint32_t w = 0; !fu_hit && w < 1000u; w++) { __asm volatile ("wfi"); wakes++; }
            if(!fu_hit) break;
            uint32_t dc = fu_c1 - fu_c0, dt = (fu_t1 - fu_t0) & 0xFFFFu;
            if(i > 0 && (int32_t)(fu_c0 - prev) <= 0) back++;   /* this handler's first read not after the last one */
            prev = fu_c1;
            if(dc == 0) zc++;
            if(dt == 0) zt++;
            if(dc < dcmin) dcmin = dc;
            if(dc > dcmax) dcmax = dc;
            if(dt < dtmin) dtmin = dt;
            if(dt > dtmax) dtmax = dt;
            /* TIM2 minus TIM6 at both reads, against the first one; a TIM6 read in the last 4096 ticks before its
             * wrap is left out (a read there may be held below the update event, docs/CLOCKS-model.md) */
            uint32_t tt[2] = { fu_t0 & 0xFFFFu, fu_t1 & 0xFFFFu }, rr[2] = { fu_r0, fu_r1 };
            for(uint32_t k = 0; k < 2u; k++)
            {
                if(tt[k] >= 0xF000u) continue;
                uint32_t o = (rr[k] - tt[k]) & 0xFFFFu;
                if(nv == 0) o0 = o;
                int32_t dv = (int32_t)(int16_t)(uint16_t)(o - o0);
                if(dv < dvmin) dvmin = dv;
                if(dv > dvmax) dvmax = dv;
                nv++;
            }
        }
        T7(0x0C) = 0; T7(0x00) = 0;
        /* the polled round (2026-12-31, the coordinator: the reads above take TIM2 and TIM6 side by side, so a model
         * whose timers keep their own sync point state passed them; tim6_test, which polls TIM2 in its waits and reads
         * TIM6 only in its pairs, did not): n times a busy wait of about 137 us on TIM2 alone, then a TIM6 and TIM2
         * pair with interrupts off; TIM2 minus TIM6 against the same first read as above (or this round's first) */
        int32_t pvmin = 0x7FFFFFFF, pvmax = -0x7FFFFFFF;
        uint32_t pv = 0;
        for(uint32_t k = 0; k < n; k++)
        {
            uint32_t w0 = T2(0x24);
            while(T2(0x24) - w0 < 137u * 64u) { }
            __asm volatile ("cpsid i" ::: "memory");
            uint32_t tq = T6(0x24) & 0xFFFFu, rq = T2(0x24);
            irq_on();
            if(tq >= 0xF000u) continue;
            uint32_t o = (rq - tq) & 0xFFFFu;
            if(nv == 0 && pv == 0) o0 = o;
            int32_t dv = (int32_t)(int16_t)(uint16_t)(o - o0);
            if(dv < pvmin) pvmin = dv;
            if(dv > pvmax) pvmax = dv;
            pv++;
        }
        T2(0x00) = 0;
        put_be(&d[2], i); put_be(&d[6], zc); put_be(&d[10], zt); put_be(&d[14], dcmin); put_be(&d[18], dcmax);
        put_be(&d[22], dtmin); put_be(&d[26], dtmax); put_be(&d[30], wakes); put_be(&d[34], back);
        put_be(&d[38], (uint32_t)dvmin); put_be(&d[42], (uint32_t)dvmax); put_be(&d[46], nv);
        put_be(&d[50], (uint32_t)pvmin); put_be(&d[54], (uint32_t)pvmax); put_be(&d[58], pv);
        return 62;
    }
    if(d[1] == 'w' && len >= 11)
    {
        uint32_t w = (d[2] & 2u) ? WORD8B : WORD8;
        uint32_t lo = get_be(&d[3]), hi = get_be(&d[7]), o0 = W32(w), o1 = W32(w + 4u);
        if((d[2] & 1u) == 0)
            __asm volatile ("strd %1, %2, [%0]\n" : : "r"(w), "r"(lo), "r"(hi) : "memory");
        else
            __asm volatile ("str %1, [%0]\n str %2, [%0, #4]\n" : : "r"(w), "r"(lo), "r"(hi) : "memory");
        put_be(&d[2], o0); put_be(&d[6], o1);
        return 10;
    }
    if(d[1] == 'd' && len >= 4)
    {
        uint32_t r = d[2] & 3u;
        fd_every = 0;
        FE_MODER = (FE_MODER & ~(0x3Fu << 16)) | (0x5u << 16);    /* PE8, PE9 outputs; PE10 input */
        FE_BSRR = (F_CMD | F_STB) << 16;
        fb_command(0x01);
        for(int i = 0; i < 24; i++) fb_write(i == 18 ? (uint8_t)(r << 6) : 0);
        fb_command(0x00);                                          /* the next command ends the frame */
        REG(0x580244F4u) |= 1u << 1;                               /* RCC APB4ENR: SYSCFG clock */
        REG(0x58000410u) = (REG(0x58000410u) & ~(0xFu << 8)) | (4u << 8);   /* EXTICR3: line 10 port E */
        REG(0x58000000u) |= 1u << 10;                              /* rising edge */
        REG(0x58000080u) |= 1u << 10;                              /* unmasked */
        fd_k = 8u >> r; fd_blocks = 0; fd_cnt = 0;
        nvic_enable(40);
        irq_on();
        fd_every = d[3] ? d[3] : 1u;
        for(uint32_t n = 0; n < 40000000u && fd_blocks < 3; n++) {}
        fd_every = 0;
        put_be(&d[2], fd_blocks); put_be(&d[6], fd_k);
        uint16_t o = 10;
        for(uint32_t b = 0; b < 3; b++) for(uint32_t j = 0; j < fd_k; j++) { put_be(&d[o], fd_i[b][j]); o += 4; }
        put_be(&d[o], fd_q0); o += 4;
        return o;
    }
    if(d[1] == 'r')
    {
        put_be(&d[2], W32(WORD8)); put_be(&d[6], W32(WORD8 + 4u)); put_be(&d[10], WORD8); put_be(&d[14], W32(WORD8 + 8u));
        put_be(&d[18], W32(WORD8B)); put_be(&d[22], W32(WORD8B + 4u)); put_be(&d[26], WORD8B);
        return 30;
    }
    if(d[1] == 'c')
    {
        char line[124];
        uint16_t n = 0;
        for(uint16_t i = 2; i < len && n < 120; i++)
            if(d[i] >= 0x20 && d[i] <= 0x7E) line[n++] = (char)d[i];
        line[n++] = '\r'; line[n++] = '\n'; line[n] = 0;
        puts_(line);
        put_be(&d[2], 0);
        return 6;
    }
    if(d[1] == 's' && len >= 5)
    {
        uint8_t bsb = (uint8_t)((d[2] & 7) * 4 + 1);
        wr8(0x001E, bsb, d[3]); wr8(0x001F, bsb, d[4]);
        put_be(&d[2], 0);
        return 6;
    }
    if(d[1] == 'g' && len >= 5)
    {
        out_pin(d[2] & 0xF, d[3] & 0xF, d[4] & 1);
        put_be(&d[2], 0);
        return 6;
    }
    if(d[1] == 'a' && len >= 3)
    {
        chain_a(d[2]);
        put_be(&d[2], 0);
        return 6;
    }
    if(d[1] == 'b' && len >= 5)
    {
        uint8_t c = d[2] & 0xF, r = (uint8_t)(((c & 1) << 3) | ((c & 2) << 1) | ((c & 4) >> 1) | ((c & 8) >> 3));
        uint8_t hi = (uint8_t)((r << 2) | (d[3] & 3)), lo = d[4];
        uint32_t e = dac_word_x(hi, lo, len >= 6 && (d[5] & 1));
        put_be(&d[2], hi); put_be(&d[6], lo); put_be(&d[10], e);
        return 14;
    }
    if(d[1] == 'm')
    {
        uint32_t a = T_SR;
        T_IFCR = 1u << 9;
        put_be(&d[2], a); put_be(&d[6], T_SR);
        return 10;
    }
    if(d[1] == 'q')
    {
        uint8_t ir = rd8(0x0015, 0), u[6];
        rd(0x0028, 0, u, 6);
        wr8(0x0015, 0, 0x40);                 // UNREACH: write 1 to clear
        put_be(&d[2], ir);
        put_be(&d[6], ((uint32_t)u[0] << 24) | ((uint32_t)u[1] << 16) | ((uint32_t)u[2] << 8) | u[3]);
        put_be(&d[10], ((uint32_t)u[4] << 8) | u[5]);
        put_be(&d[14], rd8(0x0015, 0));
        return 18;
    }
    if(d[1] == 'Y')
    {
        uint16_t rsr = rd16(0x0026, 1), hl = 0;
        uint32_t et = 0, spa = 0;
        if(rsr >= 2)
        {
            uint8_t h[2], f[48];
            uint16_t r = rd16(0x0028, 1);
            rd(r, 3, h, 2);
            hl = (uint16_t)((h[0] << 8) | h[1]);
            uint16_t fl = hl;                 // the header holds the frame alone (emulator assumption, v1.6)
            if(fl > rsr - 2) fl = (uint16_t)(rsr - 2);
            uint16_t k = fl < 48 ? fl : 48;
            rd((uint16_t)(r + 2), 3, f, k);
            wr16(0x0028, 1, (uint16_t)(r + 2 + fl));
            wr8(0x0001, 1, 0x40);             // RECV
            if(k >= 14) et = ((uint32_t)f[12] << 24) | ((uint32_t)f[13] << 16);
            if(k >= 22) et |= (uint32_t)((f[20] << 8) | f[21]);
            if(k >= 32) spa = ((uint32_t)f[28] << 24) | ((uint32_t)f[29] << 16) | ((uint32_t)f[30] << 8) | f[31];
        }
        put_be(&d[2], rsr); put_be(&d[6], hl); put_be(&d[10], et); put_be(&d[14], spa);
        return 18;
    }
    uint32_t a = 0, b = 0;
    if(d[1] == 'C' || d[1] == 'V')
    {
        if(d[1] == 'C')
        {
            if(F_CR & 1u) { F_KEYR = 0x45670123u; F_KEYR = 0xCDEF89ABu; }
            F_CCR = F_ERRS | (1u << 16);
            KEEP(0) = 0xFFFFFFFFu;
            timers_on();
            erase_masked();
        }
        for(int i = 0; i < 6; i++) put_be(&d[2 + 4 * i], KEEP(i));
        return 26;
    }
    if(d[1] == 'S') { a = KEEP(8); b = KEEP(9); }
    if((d[1] == 'L' || d[1] == 'K') && len >= 3)
    {
        uint32_t e = 0x2401E700u + 48u + (d[2] & 63u) * 96u;
        if(d[1] == 'L')
        {
            W32(e) = d[2]; W32(e + 4u) = 1234u; W32(e + 8u) = 72u; W32(e + 12u) = 0;
            for(uint32_t i = 0; i < 18; i++) W32(e + 16u + 4u * i) = 0x41424344u + i;
            W32(e + 88u) = 0xC0DEC0DEu; W32(e + 92u) = 0;
        }
        a = W32(e); b = W32(e + 16u);
    }
    if(d[1] == 'G' && len >= 3)
    {
        uint32_t t = S7 + 32u * (d[2] + 1u);
        volatile uint32_t x;
        if(F_CR & 1u) { F_KEYR = 0x45670123u; F_KEYR = 0xCDEF89ABu; }
        F_CCR = F_ERRS | (3u << 25) | (1u << 16);
        F_CR = (1u << 1) | (3u << 4);
        for(uint32_t i = 0; i < 8; i++) W32(t + 4u * i) = 0xA5000000u + ((d[2] + 1u) << 8) + i;
        flash_wait();
        F_CR = 0;
        F_CCR = F_ERRS | (3u << 25) | (1u << 16);
        x = W32(S7 + 32u * d[2]);
        a = F_SR;
        for(volatile uint32_t k = 0; k < 2000; k++) {}
        F_CCR = F_ERRS | (3u << 25);
        x = W32(S7 + 32u * d[2]);
        (void)x;
        b = F_SR;
    }
    if(d[1] == 'U' && len >= 4 && d[2] == 'r')
    {
        uint32_t sr, cfsr, w;
        REG(0xE000ED14u) |= 1u << 8;          // CCR BFHFNMIGN
        __asm volatile ("cpsid f" ::: "memory");
        F_CCR = F_ERRS | (3u << 25);
        REG(0xE000ED28u) = 0xFFFFFFFFu;       // CFSR, write 1 to clear
        w = W32(S7 + 32u * d[3]);
        sr = F_SR; cfsr = REG(0xE000ED28u);
        __asm volatile ("cpsie f" ::: "memory");
        put_be(&d[2], sr); put_be(&d[6], cfsr); put_be(&d[10], w); put_be(&d[14], KEEP(16));
        return 18;
    }
    if(d[1] == 'D' && len >= 3)
    {
        F_CCR = F_ERRS | (3u << 25);      /* SNECCERR and DBECCERR too */
        b = W32(S7 + 32u * d[2]); a = F_SR;
    }
    if(d[1] == 'B' && len >= 4)
    {
        F_CCR = F_ERRS | (3u << 25);
        b = *(volatile uint8_t *)(S7 + 32u * d[2] + (d[3] & 31u)); a = F_SR;
    }
    if(d[1] == 'Q' && len >= 3)
    {
        if(F_CR & 1u) { F_KEYR = 0x45670123u; F_KEYR = 0xCDEF89ABu; }
        F_CCR = F_ERRS | (1u << 16);
        for(uint32_t k = d[2]; k < d[2] + 2u; k++)
        {
            uint32_t t = S7 + 32u * k;
            F_CR = (1u << 1) | (3u << 4);
            for(uint32_t i = 0; i < 8; i++) W32(t + 4u * i) = 0xA5000000u + (k << 8) + i;
            a = flash_wait(); b = W32(t);
            F_CCR = 1u << 16;
            F_CR = 0;
        }
    }
    if(d[1] == 'E' || d[1] == 'P')
    {
        if(F_CR & 1u) { F_KEYR = 0x45670123u; F_KEYR = 0xCDEF89ABu; }
        F_CCR = F_ERRS | (1u << 16);
    }
    if(d[1] == 'E')
    {
        F_CR = (1u << 2) | (3u << 4) | (7u << 8);
        F_CR |= 1u << 7;
        a = flash_wait(); b = W32(S7);
        F_CR = 0;
    }
    else if(d[1] == 'P' && len >= 3)
    {
        uint32_t t = S7 + 32u * d[2];
        F_CR = (1u << 1) | (3u << 4);
        if(len >= 4) for(volatile uint32_t k = 0; k < d[3] * 64000u; k++) {}   // PG held, no write yet
        uint32_t m = len >= 5 ? d[4] * 0x01010101u : 0;   // FP slot delay xor: other data (an overwrite, T-EMU-25)
        for(int i = 0; i < 8; i++) W32(t + 4u * i) = (0xA5000000u + ((uint32_t)d[2] << 8) + i) ^ m;
        a = flash_wait(); b = W32(t);
        F_CR = 0;
    }
    else if(d[1] == 'W')
    {
        REG(0x58004800u) = 0xCCCCu; REG(0x58004800u) = 0x5555u;
        REG(0x58004804u) = 0; REG(0x58004808u) = 4000u; REG(0x58004800u) = 0xAAAAu;
    }
    else if(d[1] == 'x') { ext_arm(); a = REG(0x5800040Cu); b = REG(0x58000080u); }
    else if(d[1] == 'z') { a = REG(0x58000088u); b = REG(0xE000E200u); }
    else if(d[1] == 'y') { a = ext_cnt[3] | (ext_cnt[4] << 16); b = ext_cnt[6] | (ext_cnt[5] << 16); }
    else if(d[1] == 'p' && len >= 3) { a = REG(0x5802480Cu); REG(0x5802480Cu) = d[2]; b = REG(0x5802480Cu); }
    else if(d[1] == 'R') { a = REG(RCC_BASE + 0xD0); REG(RCC_BASE + 0xD0) = 1u << 16; b = REG(RCC_BASE + 0xD0); }
    else if(d[1] == 'M')
    {
        a = W32(0x2401E700u); b = W32(0x2401FFFCu);
        W32(0x2401E700u) = 0x4B455054u; W32(0x2401FFFCu) = 0x4B455055u;
    }
    else if(d[1] == 'X') { REG(0xE000ED0Cu) = 0x05FA0004u; for(;;) {} }
    else if(d[1] == 'N' && len >= 4 && d[3] == 't')
    {
        __asm volatile ("cpsid f");           // T-EMU-29 (2026-12-01): a thread-mode stretch with FAULTMASK set
        for(volatile uint32_t k = 0; k < d[2] * 6400u; k++) {}
        __asm volatile ("cpsie f");
    }
    else if((d[1] == 'H' || d[1] == 'N') && len >= 3)
    {
        spin_ms = d[2];
        spin_fm = d[1] == 'N';
        REG(0xE000E100u) = 1u << 28;      /* ISER0: TIM2 */
        REG(0xE000E200u) = 1u << 28;      /* ISPR0: pended, taken at once */
        __asm volatile ("dsb\n isb\n");
    }
    else if(d[1] == 'I' && len >= 6) wr(0x000F, 0, &d[2], 4);   // T-EMU-36: an address move
    else if(d[1] == 'O' && len >= 3)
    {
        if(us == 0)
        {
            wr8(0x0000, 5, 0x02); wr16(0x0004, 5, 1024); wr8(0x0001, 5, 0x01);   // socket 1: UDP 1024
            us = 1;
        }
        wr8(0x0001, 1, 0x10);                 // CLOSE socket 0
        wr8(0x0000, 1, (uint8_t)(0x04 | (d[2] & 0xF0)));
        wr8(0x0001, 1, 0x01);                 // OPEN
        a = rd8(0x0003, 1); b = rd8(0x0003, 5);
    }
    else if(d[1] == 'J')
    {
        // undoes FO in the same boot: socket 0 UDP 1024 again, socket 1 closed, the commands on socket 0
        wr8(0x0001, 1, 0x10);                 // CLOSE socket 0 (MACRAW)
        wr8(0x0000, 1, 0x02); wr16(0x0004, 1, 1024); wr8(0x0001, 1, 0x01);   // socket 0: UDP 1024
        wr8(0x0001, 5, 0x10);                 // CLOSE socket 1
        us = 0;
        a = rd8(0x0003, 1); b = rd8(0x0003, 5);
    }
    else if(d[1] == 'A' && len >= 3)
    {
        uint8_t f[60], m[6], ip[4];
        uint16_t n = 42;
        rd(0x0009, 0, m, 6); rd(0x000F, 0, ip, 4);
        for(int i = 0; i < 60; i++) f[i] = 0;
        for(int i = 0; i < 6; i++) { f[i] = 0xFF; f[6 + i] = m[i]; }
        if(d[2] == 2) { f[12] = 0x88; f[13] = 0xB5; for(int i = 14; i < 60; i++) f[i] = (uint8_t)i; n = 60; }
        else
        {
            static const uint8_t h[8] = { 0x00, 0x01, 0x08, 0x00, 6, 4, 0x00, 0x01 };   // Ethernet, IPv4, request
            f[12] = 0x08; f[13] = 0x06;
            for(int i = 0; i < 8; i++) f[14 + i] = h[i];
            for(int i = 0; i < 6; i++) f[22 + i] = m[i];
            if(d[2] == 1) for(int i = 0; i < 4; i++) { f[28 + i] = ip[i]; f[38 + i] = ip[i]; }
            else { f[38] = 169; f[39] = 254; f[40] = 1; f[41] = 2; }
        }
        uint16_t w = rd16(0x0024, 1);
        wr(w, 2, f, n);
        wr16(0x0024, 1, (uint16_t)(w + n));
        wr8(0x0001, 1, 0x20);                 // SEND
        a = (rd8(0x0002, 1) >> 4) & 1u; wr8(0x0002, 1, 0x10); b = n;
    }
    else if(d[1] == 'Z') { a = rd8(0x0015, 0); wr8(0x0015, 0, 0x80); b = rd8(0x0015, 0); }
    else if(d[1] == 'k' && len >= 6) { a = REG(get_be(&d[2])); }
    else if(d[1] == 'U') { REG(0xE000ED24u) |= (len >= 3 && d[2] == 'b') ? 1u << 17 : 1u << 18; a = REG(0xE000ED24u); }
    else if(d[1] == 'T' && len >= 4)
    {
        // PH6 pull changes from the image while the bench drives the pin (T-EMU-32): d[2] pairs of
        // pull-up then no pull, each change followed by d[3] x 1000 spin loops; ends with no pull
        for(uint32_t k = 0; k < d[2]; k++)
            for(uint32_t u = 0; u < 2; u++)
            {
                REG(GPIO(H) + 0x0C) = (REG(GPIO(H) + 0x0C) & ~(3u << 12)) | ((u == 0 ? 1u : 0u) << 12);
                a++;
                for(volatile uint32_t w = 0; w < 1000u * d[3]; w++) {}
            }
    }
    else if(d[1] == 'F')
    {
        for(uint32_t i = 0; i < 11; i++) put_be(&d[2 + 4 * i], KEEP(16 + i));
        return 46;
    }
    put_be(&d[2], a); put_be(&d[6], b);
    return 10;
}

int main(void)
{
    console_init();
    puts_("bench net_test\r\n");
    RCC_AHB4ENR |= 0xFFu;                 /* GPIOA..GPIOH */
    RCC_APB4ENR |= 1u << 5;               /* SPI6EN */

    /* his/85 safe state: T/R at RX levels, both SPI1 chains output-disabled,
     * PA DAC in reset, codec in reset, PD12 low */
    out_pin(F, 4, 1); out_pin(F, 6, 0); out_pin(C, 7, 0); out_pin(H, 11, 0);
    out_pin(A, 10, 1); out_pin(H, 10, 1);
    out_pin(B, 14, 0); out_pin(B, 10, 0); out_pin(D, 12, 0);

    /* CH394: CS# high, release RST# */
    out_pin(G, 15, 1);
    out_pin(B, 5, 0); out_pin(B, 5, 1);
    S_CFG1 = 7u | (3u << 28);             /* 8-bit, clock / 16 */
    S_CFG2 = (1u << 22) | (1u << 26);     /* master, software slave management */
    S_CR1 = (1u << 12) | 1u;              /* SSI, SPE */
    S_CR1 |= 1u << 9;                     /* CSTART */

    static const uint8_t gar[4] = { 192, 168, 73, 1 }, sub[4] = { 255, 255, 255, 0 }, ip[4] = { 192, 168, 73, 10 };
    wr(0x0001, 0, gar, 4);
    wr(0x0005, 0, sub, 4);
    wr(0x000F, 0, ip, 4);
    test_result("net_link", (rd8(0x002E, 0) & 1) != 0, "phycfgr", rd8(0x002E, 0));

    /* socket 0: UDP on port 1024 */
    wr8(0x0000, 1, 0x02);
    wr16(0x0004, 1, 1024);
    wr8(0x0001, 1, 0x01);
    test_result("net_udp_open", rd8(0x0003, 1) == 0x22, "sr", rd8(0x0003, 1));
    puts_("net ready\r\n");

    uint32_t echoes = 0;
    for(;;)
    {
        uint8_t sb = (uint8_t)(1 + 4 * us);   // the command socket's register block; TX sb + 1, RX sb + 2
        uint16_t rsr = rd16(0x0026, sb);
        if(rsr < 8) continue;
        uint16_t rxrd = rd16(0x0028, sb);
        uint8_t hdr[8];
        rd(rxrd, (uint8_t)(sb + 2), hdr, 8);
        uint16_t len = (uint16_t)((hdr[6] << 8) | hdr[7]);
        uint8_t data[512];
        if(len > sizeof data) len = sizeof data;
        rd((uint16_t)(rxrd + 8), (uint8_t)(sb + 2), data, len);
        wr16(0x0028, sb, (uint16_t)(rxrd + 8 + len));
        wr8(0x0001, sb, 0x40);            // RECV
        if(len >= 2 && data[0] == 'F' && ((data[1] >= 'A' && data[1] <= 'Z') || data[1] == 'p' || data[1] == 'x' || data[1] == 'y' || data[1] == 'z' || data[1] == 'b' || data[1] == 'q' || data[1] == 'g' || data[1] == 'a' || data[1] == 's' || data[1] == 'c' || data[1] == 'w' || data[1] == 'r' || data[1] == 'd' || data[1] == 'm' || data[1] == 'k' || data[1] == 'v' || data[1] == 'u')) len = command(data, len);
        sb = (uint8_t)(1 + 4 * us);       // FO moves the command socket to 1
        wr(0x000C, sb, hdr, 4);           // DIPR = sender
        wr(0x0010, sb, &hdr[4], 2);       // DPORT = sender port
        uint16_t txwr = rd16(0x0024, sb);
        wr(txwr, (uint8_t)(sb + 1), data, len);
        wr16(0x0024, sb, (uint16_t)(txwr + len));
        wr8(0x0001, sb, 0x20);            // SEND
        wr8(0x0002, sb, 0x10);            // clear SEND_OK
        echoes++;
        puts_("echo "); putdec(echoes); puts_("\r\n");
    }
}
