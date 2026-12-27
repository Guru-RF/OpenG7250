/* WFE wake self-test (own test scaffolding, 2026-12-12; the coordinator's go after fw-m4's never-mask DRDY image still
 * showed one-period late services with the thread asleep in WFE). From his/80 only: DRDY = PE10 (EXTI10, rising), a
 * rising STB with CMD high latches a command byte. The thread sleeps in WFE; the EXTI15_10 handler stamps the DWT
 * cycle counter at entry and latches the RX read command 0x04 (so the FPGA model's service trace times each service)
 * for N edges. Printed: the intervals between handler entries, in units of the median interval (one DRDY period):
 * a histogram (below 0.5, 0.5 to 0.9, 0.9 to 1.1, 1.1 to 1.5, 1.5 to 2.5, 2.5 and above), the largest, and the count
 * of late wakes (an interval of 1.5 periods or more: an edge served one period or more late). The test passes when
 * it saw its N edges and (since 2026-12-27, wfe_wake_late) had no late wake: the emulator wakes a WFE sleeper on the
 * edge at once (40000 of 40000 one period apart at 916c1e7b, plain and with G7250_STORE_HOOKS). */
#include "bench.h"

#define GPIOE 0x58021000u
#define E_MODER REG(GPIOE + 0x00)
#define E_BSRR  REG(GPIOE + 0x18)
#define CMD (1u << 8)
#define STB (1u << 9)
#define SYSCFG_EXTICR3 REG(0x58000400u + 0x10)
#define EXTI_RTSR1  REG(0x58000000u + 0x00)
#define EXTI_IMR1   REG(0x58000000u + 0x80)
#define EXTI_PR1    REG(0x58000000u + 0x88)
#define DEMCR    REG(0xE000EDFCu)
#define DWT_CTRL REG(0xE0001000u)
#define CYC      REG(0xE0001004u)

#define N 40000u                       /* edges: about 0.83 s at 48 kHz */

static volatile uint32_t n, last, first;
static volatile uint32_t ivl[N];       /* intervals between handler entries, in cycles */

void EXTI15_10_IRQHandler(void)
{
    uint32_t t = CYC;
    if(EXTI_PR1 & (1u << 10))
    {
        EXTI_PR1 = 1u << 10;
        E_BSRR = (0xFFu << 16) | 0x04u | CMD;  /* latch 0x04: the model's service trace sees the read */
        E_BSRR = STB;
        E_BSRR = (STB | CMD) << 16;
        if(n == 0) first = t;
        else if(n <= N) ivl[n - 1] = t - last;
        last = t;
        n++;
    }
}

static uint32_t median(void)
{
    /* the median of the first 2000 intervals by counting (no sort needed: intervals cluster at one period) */
    uint32_t lo = 0xFFFFFFFFu, hi = 0;
    for(uint32_t i = 0; i < 2000; i++) { if(ivl[i] < lo) lo = ivl[i]; if(ivl[i] > hi) hi = ivl[i]; }
    while(lo < hi)
    {
        uint32_t mid = lo + (hi - lo) / 2, below = 0;
        for(uint32_t i = 0; i < 2000; i++) if(ivl[i] <= mid) below++;
        if(below >= 1000) hi = mid; else lo = mid + 1;
    }
    return lo;
}

int main(void)
{
    console_init();
    puts_("bench wfewake_test\r\n");
    DEMCR |= 1u << 24; CYC = 0; DWT_CTRL |= 1u;
    RCC_AHB4ENR |= 1u << 4;   /* GPIOEEN */
    RCC_APB4ENR |= 1u << 1;   /* SYSCFGEN */
    E_MODER = (E_MODER & ~(0xFFFFFu)) | 0x55555u;          /* PE0-PE9 outputs (D0-D7, CMD, STB); PE10 input */
    E_BSRR = (CMD | STB) << 16;
    SYSCFG_EXTICR3 = (SYSCFG_EXTICR3 & ~(0xFu << 8)) | (4u << 8);   /* EXTI10 from port E */
    EXTI_RTSR1 |= 1u << 10;
    EXTI_IMR1 |= 1u << 10;
    nvic_enable(40);          /* EXTI15_10 */
    irq_on();
    while(n <= N) __asm volatile ("wfe");
    EXTI_IMR1 &= ~(1u << 10);

    uint32_t m = median(), h[6] = {0}, late = 0, max = 0;
    for(uint32_t i = 0; i < N; i++)
    {
        uint32_t v = ivl[i], q = m ? (v * 10u + m / 2) / m : 0;   /* tenths of a period */
        h[q < 5 ? 0 : q < 9 ? 1 : q <= 11 ? 2 : q < 15 ? 3 : q < 25 ? 4 : 5]++;
        if(q >= 15) late++;
        if(v > max) max = v;
    }
    puts_("WFE median_cycles "); putdec(m);
    puts_(" n "); putdec(N);
    puts_(" hist_lt0.5 "); putdec(h[0]); puts_(" 0.5-0.9 "); putdec(h[1]); puts_(" 0.9-1.1 "); putdec(h[2]);
    puts_(" 1.1-1.5 "); putdec(h[3]); puts_(" 1.5-2.5 "); putdec(h[4]); puts_(" ge2.5 "); putdec(h[5]);
    puts_(" late "); putdec(late); puts_(" max_cycles "); putdec(max); puts_(" span_cycles "); putdec(last - first);
    puts_("\r\n");
    test_result("wfe_wake_edges", m > 0 && n > N, "median", m);
    /* since 2026-12-27 (the coordinator, after fw-m4's single-miss services with the core in WFE): judged, no late
     * wake at all (an interval of 1.5 periods or more), so a model change that slows the WFE wake fails the smoke */
    test_result("wfe_wake_late", late == 0, "late", late);
    bench_done();
    for(;;) __asm volatile ("wfi");
}
