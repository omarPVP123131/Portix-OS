// kernel/src/arch/mod.rs — CPU Architecture & Low-Level Hardware Abstraction Layer (HAL)
// Contains strictly CPU-specific architecture primitives:
// - Hardware Interrupt Descriptor Table (IDT) and Interrupt Service Routines (ISR)
// - Hardware ports, registers (CR0-CR4, MSRs), CPUID, and Long Mode setup
// - Symmetric Multiprocessing (SMP) and Per-CPU Local APIC
// - Hardware spinlocks and synchronizations
// - Ring-3 transitions, context switching, and CPU halt/power primitives
// - Hardware Virtualization (VMX, SVM, MicroVM)

pub mod halt;
pub mod debug_regs;
pub mod fpu;
pub mod idt;
pub mod percpu;
pub mod hardware;
pub mod isr_handlers;
pub mod ring3;
pub mod spinlock;
pub mod bkl;
pub mod smp;

// Re-export spinlock for convenient access
pub use spinlock::Spinlock;
