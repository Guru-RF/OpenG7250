/* Idle self-test program (own test scaffolding, ARM v7-M SysTick). The pacer's self-test (T-EMU-49) needs a program
 * that idles the way a product image does, so the emulation can run ahead of real time: SysTick at 1 kHz on the
 * reset clock (HSI 64 MHz), WFI between ticks, nothing else. net_test busy-polls and runs at about 0.3 of real time
 * on m5, so it cannot show a time scale. Runs as a product-style image at 0x08020000. */
#include "bench.h"

static volatile uint32_t ticks;

void SysTick_Handler(void) { ticks++; }

int main(void)
{
    console_init();
    puts_("idle_test: start\r\n");
    REG(0xE000E014u) = 64000u - 1u;   /* SYST_RVR: 1 ms at 64 MHz */
    REG(0xE000E018u) = 0u;            /* SYST_CVR */
    REG(0xE000E010u) = 7u;            /* SYST_CSR: processor clock, interrupt, enable */
    for(;;) { __asm volatile ("wfi"); }
}
