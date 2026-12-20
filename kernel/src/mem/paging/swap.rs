//! Intercambio a disco (swap) y estadísticas de memoria virtual.
//!
//! Separado de `mem/paging.rs` sin cambios en el código (T-262).

use super::*;

// ── Gestor de Espacio de Intercambio (Swap Space) ───────────────────────────
pub const SWAP_SLOTS_MAX: usize = 1024; // 1024 páginas = 4 MB de swap

pub struct SwapManager {
    pub slots: [bool; SWAP_SLOTS_MAX],
    pub pages: alloc::collections::BTreeMap<u32, alloc::vec::Vec<u8>>,
}

impl SwapManager {
    pub const fn new() -> Self {
        Self {
            slots: [false; SWAP_SLOTS_MAX],
            pages: alloc::collections::BTreeMap::new(),
        }
    }

    pub fn alloc_slot(&mut self) -> Option<u32> {
        for (i, used) in self.slots.iter_mut().enumerate() {
            if !*used {
                *used = true;
                return Some(i as u32);
            }
        }
        None
    }

    pub fn free_slot(&mut self, slot: u32) {
        if (slot as usize) < SWAP_SLOTS_MAX {
            self.slots[slot as usize] = false;
            self.pages.remove(&slot);
        }
    }

    pub fn swap_out(&mut self, slot: u32, paddr: usize) -> bool {
        if (slot as usize) >= SWAP_SLOTS_MAX {
            return false;
        }
        let mut buf = alloc::vec::Vec::with_capacity(PAGE_SIZE);
        buf.resize(PAGE_SIZE, 0);
        // SAFETY: `paddr` es la traducción presente de una página alineada (`swap_page_out`):
        // 4 KiB de RAM accesibles por su alias; `buf` mide PAGE_SIZE y es otro objeto.
        unsafe {
            core::ptr::copy_nonoverlapping(phys_to_virt(paddr) as *const u8, buf.as_mut_ptr(), PAGE_SIZE);
        }
        self.pages.insert(slot, buf);
        SWAP_OUT_TOTAL.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub fn swap_in(&mut self, slot: u32, paddr: usize) -> bool {
        if let Some(buf) = self.pages.get(&slot) {
            // SAFETY: `paddr` es una página de 4 KiB recién reservada (`swap_page_in`, con
            // `alloc_page_table`) que nadie más ve; `buf` mide PAGE_SIZE (`swap_out`).
            unsafe {
                core::ptr::copy_nonoverlapping(buf.as_ptr(), phys_to_virt(paddr) as *mut u8, PAGE_SIZE);
            }
            SWAP_IN_TOTAL.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    pub fn used_count(&self) -> usize {
        self.slots.iter().filter(|&&u| u).count()
    }
}

pub static SWAP_MANAGER: crate::arch::spinlock::Spinlock<SwapManager> =
    crate::arch::spinlock::Spinlock::new(SwapManager::new());

/// Desaloja una página de memoria física y la transfiere al espacio de intercambio (Swap Out)
pub fn swap_page_out(cr3: u64, vaddr: usize) -> Result<u32, &'static str> {
    let aligned = page_align_down(vaddr);
    let (paddr, _) = translate(cr3, aligned).ok_or("pagina no traducible")?;
    let mut sm = SWAP_MANAGER.lock();
    let slot = sm.alloc_slot().ok_or("swap lleno")?;
    if !sm.swap_out(slot, paddr) {
        sm.free_slot(slot);
        return Err("fallo al volcar en swap");
    }
    let swap_pte = ((slot as u64) << 12) | SWAP_FLAG | USER;
    let _ = map_page(cr3, aligned, 0, swap_pte);
    flush_tlb_page_en(cr3, aligned);
    Ok(slot)
}

/// Recupera una página desde el espacio de intercambio a la memoria física (Swap In)
pub fn swap_page_in(cr3: u64, vaddr: usize) -> Result<(), &'static str> {
    let aligned = page_align_down(vaddr);
    let (pte_val, flags) = translate(cr3, aligned).ok_or("pagina no traducible")?;
    if flags & SWAP_FLAG == 0 {
        return Err("pagina no en swap");
    }
    let slot = ((pte_val >> 12) & 0xFFFFF) as u32;
    let new_page = alloc_page_table().ok_or("sin memoria para swap-in")?;
    let mut sm = SWAP_MANAGER.lock();
    if !sm.swap_in(slot, new_page) {
        return Err("error leyendo de swap");
    }
    sm.free_slot(slot);
    let new_flags = PRESENT | WRITABLE | USER | ACCESSED | DIRTY;
    let _ = map_page(cr3, aligned, new_page, new_flags);
    flush_tlb_page_en(cr3, aligned);
    Ok(())
}

/// Devuelve métricas de memoria virtual avanzada: (cow_faults, cow_cloned, demand_faults, swap_in, swap_out, swap_used)
pub fn get_vm_advanced_stats() -> (u64, u64, u64, u64, u64, usize) {
    let cow_f = COW_FAULTS_TOTAL.load(Ordering::Relaxed);
    let cow_c = COW_PAGES_CLONED.load(Ordering::Relaxed);
    let dem_f = DEMAND_FAULTS_TOTAL.load(Ordering::Relaxed);
    let sw_in = SWAP_IN_TOTAL.load(Ordering::Relaxed);
    let sw_out = SWAP_OUT_TOTAL.load(Ordering::Relaxed);
    let sw_used = SWAP_MANAGER.lock().used_count();
    (cow_f, cow_c, dem_f, sw_in, sw_out, sw_used)
}

pub fn map_range(cr3: u64, vaddr_start: usize, paddr_start: usize, pages: usize, flags: u64) -> Result<(), &'static str> {
    for i in 0..pages {
        map_page(cr3, vaddr_start + i * PAGE_SIZE, paddr_start + i * PAGE_SIZE, flags)?;
    }
    Ok(())
}

pub fn map_page_user(cr3: u64, vaddr: usize, paddr: usize) -> Result<(), &'static str> {
    // [T1b.2] Pila, brk y mmap anónimo nacen NO ejecutables (W^X); PROT_EXEC se
    // concede después con `mprotect_range` (sys_mmap aplica `prot` real).
    map_page(cr3, vaddr, paddr, PRESENT | WRITABLE | USER | ACCESSED | DIRTY | nx_bit())
}
