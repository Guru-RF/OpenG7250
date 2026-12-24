/* Basic timers TIM6 and TIM7 self-test (own test scaffolding, from ST RM0468; 2026-12-22, the coordinator's go for
 * fw-m4's KH1 backstop on a 1 ms basic-timer interrupt). TIM2 (the model's general-purpose timer, already checked) at
 * 1 MHz is the reference clock. Checked:
 *   - UG with URS 0 sets UIF; a write of 0 clears it (rc_w0);
 *   - OPM: TIM7 in one-pulse mode stops (CEN clear) after its one update, UIF set;
 *   - TIM6 at PSC 63, ARR 999 (1 ms) and TIM7 at ARR 1999 (2 ms), update interrupts on NVIC lines 54 (TIM6_DAC) and 55
 *     (TIM7): over 100 ms of TIM2 time, 100 and 50 interrupts, within one;
 *   - preemption: TIM6 at a higher priority (0x00) than EXTI15_10 (0x80); EXTI15_10 pended through the NVIC, its handler
 *     spinning 5 ms of TIM2 time: TIM6's interrupt is still taken inside it (at least 4 times). */
#include "bench.h"

#define TIM2 0x40000000u
#define TIM6 0x40001000u
#define TIM7 0x40001400u
#define T2(o) REG(TIM2 + (o))
#define T6(o) REG(TIM6 + (o))
#define T7(o) REG(TIM7 + (o))
#define IPR(n) (*(volatile uint8_t *)(0xE000E400u + (n)))
#define NVIC_ISPR(n) REG(0xE000E200u + 4u * (n))

static volatile uint32_t u6, u7, u6_in_exti, exti_runs, in_exti;

void TIM6_DAC_IRQHandler(void)
{
    if(T6(0x10) & 1u) { T6(0x10) = 0; u6++; if(in_exti) u6_in_exti++; }
}

void TIM7_IRQHandler(void)
{
    if(T7(0x10) & 1u) { T7(0x10) = 0; u7++; }
}

void EXTI15_10_IRQHandler(void)
{
    in_exti = 1;
    uint32_t t0 = T2(0x24);
    while(T2(0x24) - t0 < 5000u) { }
    in_exti = 0;
    exti_runs++;
}

static void wait_us(uint32_t us)
{
    uint32_t t0 = T2(0x24);
    while(T2(0x24) - t0 < us) { }
}

int main(void)
{
    console_init();
    puts_("bench tim6_test\r\n");
    RCC_APB1LENR |= 1u | (1u << 4) | (1u << 5);   /* TIM2EN, TIM6EN, TIM7EN */
    T2(0x28) = 63; T2(0x2C) = 0xFFFFFFFFu; T2(0x14) = 1; T2(0x10) = 0; T2(0x00) = 1;

    /* UG sets UIF (URS 0), a write of 0 clears it */
    T6(0x28) = 63; T6(0x2C) = 999; T6(0x14) = 1;
    uint32_t s1 = T6(0x10) & 1u;
    T6(0x10) = 0;
    uint32_t s2 = T6(0x10) & 1u;
    test_result("tim6_ug_sets_uif_rc_w0", s1 == 1u && s2 == 0u, "sr_after_ug_then_clear", (s1 << 4) | s2);

    /* OPM: one update, then CEN clear */
    T7(0x28) = 63; T7(0x2C) = 99; T7(0x14) = 1; T7(0x10) = 0;
    T7(0x00) = 8u | 1u;                            /* OPM | CEN */
    wait_us(400);
    uint32_t cr = T7(0x00), sr = T7(0x10);
    test_result("tim7_opm_stops_after_one_update", (cr & 1u) == 0 && (sr & 1u) == 1u, "cr1_sr", (cr << 8) | sr);
    T7(0x10) = 0;

    /* update interrupts: TIM6 1 ms, TIM7 2 ms; TIM6 above EXTI15_10 */
    IPR(54) = 0x00; IPR(55) = 0x40; IPR(40) = 0x80;
    T6(0x10) = 0; T6(0x0C) = 1; T6(0x00) = 1;
    T7(0x28) = 63; T7(0x2C) = 1999; T7(0x14) = 1; T7(0x10) = 0; T7(0x0C) = 1; T7(0x00) = 1;
    nvic_enable(54); nvic_enable(55); nvic_enable(40);
    irq_on();
    while(u6 < 10u) { }
    uint32_t a6 = u6, a7 = u7, t0 = T2(0x24);
    while(T2(0x24) - t0 < 100000u) { }
    uint32_t n6 = u6 - a6, n7 = u7 - a7;
    test_result("tim6_update_irq_1ms", n6 >= 99u && n6 <= 101u, "per_100ms", n6);
    test_result("tim7_update_irq_2ms", n7 >= 49u && n7 <= 51u, "per_100ms", n7);

    /* CNT counts between update events, read live (2026-12-24, the coordinator for fw-m4's DL1, which times its
     * services by TIM6 CNT): around a short busy span with no timer read (1200 instructions or so), TIM6 CNT (1 MHz,
     * mod 1000) moves exactly as TIM2's 1 MHz count does, within 2; at 8 phases of the period (137 us apart), 7 or more
     * distinct starting values. Interrupts off around each pair so both reads sit together. Each pair is printed
     * (CNTPAIR): emulated time advances in steps (on 7c0fe8a0 the span read 0 or 8 us on both timers alike), so a span
     * shorter than a step can read 0 on every timer; that is the emulator's time step, not TIM6's counter. */
    uint32_t cok = 0, cdist = 0, cprev = 0xFFFFFFFFu, cd6 = 0, cd2 = 0, czero = 0;
    for(uint32_t i = 0; i < 8u; i++)
    {
        __asm volatile ("cpsid i" ::: "memory");
        uint32_t c0 = T6(0x24), r0 = T2(0x24);
        for(volatile uint32_t k = 0; k < 200u; k++) { }
        uint32_t c1 = T6(0x24), r1 = T2(0x24);
        irq_on();
        puts_("CNTPAIR "); putdec(i); puts_(" tim6 "); putdec(c0); puts_(" "); putdec(c1);
        puts_(" tim2 "); putdec(r0); puts_(" "); putdec(r1); puts_("\r\n");
        cd6 = (c1 + 1000u - c0) % 1000u; cd2 = r1 - r0;
        if(cd2 < 900u && cd6 + 2u >= cd2 && cd6 <= cd2 + 2u) cok++;
        if(cd2 == 0u) czero++;
        if(c0 != cprev) cdist++;
        cprev = c0;
        wait_us(137);
    }
    test_result("tim6_cnt_counts_between_updates", cok == 8u && cdist >= 7u, "ok8_distinct8_zero8_lastd6_lastd2",
                (cok << 28) | (cdist << 24) | (czero << 20) | ((cd6 & 0x3FFu) << 10) | (cd2 & 0x3FFu));

    /* preemption of a long EXTI15_10 handler (pended through the NVIC) by TIM6's higher-priority interrupt */
    NVIC_ISPR(40u >> 5) = 1u << (40u & 31u);
    while(exti_runs == 0) { }
    test_result("tim6_preempts_exti15_10", u6_in_exti >= 4u, "tim6_irqs_inside_5ms_exti", u6_in_exti);
    bench_done();
    for(;;) __asm volatile ("wfi");
}
