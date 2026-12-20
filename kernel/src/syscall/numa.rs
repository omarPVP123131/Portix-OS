// kernel/src/syscall/numa.rs
//
// [2.2.0] Políticas de memoria NUMA con la semántica de Linux en una máquina de
// UN nodo (el 0, el único con memoria en Portix).
//
// Antes eran maquetas: `set_mempolicy` validaba el modo y no guardaba nada,
// `get_mempolicy` devolvía siempre MPOL_DEFAULT con la máscara {0} (Linux da la
// máscara vacía para la política por defecto) y aceptaba `maxnode` 0,
// `move_pages` no rellenaba `status`, `migrate_pages` aceptaba nodos que no
// existen y rechazaba el pid 0 (el propio proceso), y `set_mempolicy_home_node`
// aceptaba nodos hasta el 1024 y rechazaba `len` 0 (Linux devuelve 0).
//
// Ahora la política se guarda por proceso (`Process::mempol_mode/_nodos`), se
// hereda en `fork` y se conserva en `execve`, como en Linux. Con un solo nodo no
// hay nada que mover: `migrate_pages` devuelve 0 páginas sin migrar y
// `move_pages` informa el nodo 0 de cada página presente.
//
// Referencia: mm/mempolicy.c y mm/migrate.c de Linux (get_nodes, mpol_new,
// do_get_mempolicy, copy_nodes_to_user, kernel_migrate_pages, do_pages_stat).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::mem::paging;
use crate::process;

const MPOL_DEFAULT: i32 = 0;
const MPOL_PREFERRED: i32 = 1;
const MPOL_BIND: i32 = 2;
const MPOL_INTERLEAVE: i32 = 3;
const MPOL_LOCAL: i32 = 4;
const MPOL_PREFERRED_MANY: i32 = 5;
const MPOL_WEIGHTED_INTERLEAVE: i32 = 6;
const MPOL_MAX: i32 = 7;

const MPOL_F_NUMA_BALANCING: i32 = 1 << 13;
const MPOL_F_RELATIVE_NODES: i32 = 1 << 14;
const MPOL_F_STATIC_NODES: i32 = 1 << 15;
const MPOL_MODE_FLAGS: i32 = MPOL_F_STATIC_NODES | MPOL_F_RELATIVE_NODES | MPOL_F_NUMA_BALANCING;
const MPOL_F_USER_NODES: i32 = MPOL_F_STATIC_NODES | MPOL_F_RELATIVE_NODES;

const MPOL_F_NODE: u32 = 1;
const MPOL_F_ADDR: u32 = 2;
const MPOL_F_MEMS_ALLOWED: u32 = 4;

const MPOL_MF_MOVE: i32 = 1 << 1;
const MPOL_MF_MOVE_ALL: i32 = 1 << 2;

/// MAX_NUMNODES de un núcleo x86-64 típico (NODES_SHIFT = 10).
const MAX_NUMNODES: usize = 1024;
/// Nodos con memoria: sólo el 0.
const ONLINE: u64 = 1;
const PAGE: usize = 4096;

const EPERM: i32 = -1;
const ENOENT: i32 = -2;
const ESRCH: i32 = -3;
const EFAULT: i32 = -14;
const ENODEV: i32 = -19;
const EINVAL: i32 = -22;

/// Máscara de nodos leída del usuario: los nodos 0-63 y si hay alguno mayor
/// (todos inexistentes aquí).
#[derive(Clone, Copy, Default)]
struct Nodes { low: u64, high: bool }

impl Nodes {
    fn empty(&self) -> bool { self.low == 0 && !self.high }
    /// ¿Todos sus nodos tienen memoria? (con un solo nodo: ¿sólo el 0?)
    fn within_online(&self) -> bool { !self.high && self.low & !ONLINE == 0 }
}

/// `get_nodes` de Linux: `maxnode` cuenta bits más uno; NULL o `maxnode` == 1
/// dan la máscara vacía; más de una página de bits es -EINVAL (también
/// `maxnode` 0, que al restar uno da la vuelta), y los bits a partir de
/// MAX_NUMNODES deben ser cero.
fn read_nodes(ptr: usize, maxnode: usize) -> Result<Nodes, i32> {
    let bits = maxnode.wrapping_sub(1);
    if bits == 0 || ptr == 0 { return Ok(Nodes::default()); }
    if bits > PAGE * 8 { return Err(EINVAL); }
    let words = (bits + 63) / 64;
    let mut n = Nodes::default();
    for w in 0..words {
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, ptr + w * 8, 8).is_err() { return Err(EFAULT); }
        let mut v = u64::from_ne_bytes(b);
        let bits_here = bits - w * 64;
        if bits_here < 64 { v &= (1u64 << bits_here) - 1; }
        if v == 0 { continue; }
        if w * 64 >= MAX_NUMNODES { return Err(EINVAL); }
        if w == 0 { n.low = v; } else { n.high = true; }
    }
    Ok(n)
}

/// `copy_nodes_to_user` de Linux con nr_node_ids = 1: copia
/// ALIGN(maxnode-1, 64)/8 bytes, la primera palabra con los nodos y el resto
/// a cero; más de una página es -EINVAL.
fn write_nodes(ptr: usize, maxnode: usize, nodes: u64) -> i32 {
    let mut copy_buf = (maxnode.wrapping_sub(1).wrapping_add(63) / 64).wrapping_mul(8);
    if copy_buf > 8 {
        if copy_buf > PAGE { return EINVAL; }
        let zeros = [0u8; PAGE];
        if paging::copy_to_user(ptr + 8, &zeros[..copy_buf - 8]).is_err() { return EFAULT; }
        copy_buf = 8;
    }
    if copy_buf > 0 && paging::copy_to_user(ptr, &nodes.to_ne_bytes()[..copy_buf]).is_err() { return EFAULT; }
    0
}

pub fn set_mempolicy(raw_mode: i32, nmask: usize, maxnode: usize) -> i32 {
    // sanitize_mpol_flags
    let flag_bits = raw_mode & MPOL_MODE_FLAGS;
    let mode = raw_mode & !MPOL_MODE_FLAGS;
    if mode < 0 || mode >= MPOL_MAX { return EINVAL; }
    if flag_bits & MPOL_F_USER_NODES == MPOL_F_USER_NODES { return EINVAL; }
    if flag_bits & MPOL_F_NUMA_BALANCING != 0 && mode != MPOL_BIND && mode != MPOL_PREFERRED_MANY { return EINVAL; }
    let n = match read_nodes(nmask, maxnode) { Ok(n) => n, Err(e) => return e };
    // mpol_new + mpol_set_nodemask
    let (final_mode, nodes) = match mode {
        MPOL_DEFAULT => {
            if !n.empty() { return EINVAL; }
            (0, 0u64)
        }
        MPOL_LOCAL => {
            if !n.empty() || flag_bits & MPOL_F_USER_NODES != 0 { return EINVAL; }
            (MPOL_LOCAL | flag_bits, 0)
        }
        MPOL_PREFERRED if n.empty() => {
            if flag_bits & MPOL_F_USER_NODES != 0 { return EINVAL; }
            (MPOL_LOCAL | flag_bits, 0)
        }
        _ => {
            if n.empty() { return EINVAL; }
            // Nodos efectivos: con MPOL_F_RELATIVE_NODES la máscara se pliega
            // sobre los permitidos (con uno, cualquier bit cae en el 0); si no,
            // se cruza con ellos y tiene que quedar alguno.
            let effective_ids = if flag_bits & MPOL_F_RELATIVE_NODES != 0 { ONLINE } else { n.low & ONLINE };
            if effective_ids == 0 { return EINVAL; }
            // Con STATIC/RELATIVE Linux guarda e informa la máscara del usuario.
            let saved = if flag_bits & MPOL_F_USER_NODES != 0 { n.low } else { effective_ids };
            (mode | flag_bits, saved)
        }
    };
    match process::current_process() {
        Some(p) => { p.mempol_mode = final_mode; p.mempol_nodes = nodes; 0 }
        None => ESRCH,
    }
}

pub fn get_mempolicy(policy: usize, nmask: usize, maxnode: usize, addr: usize, flag_bits: u32) -> i32 {
    // kernel_get_mempolicy: maxnode < nr_node_ids
    if nmask != 0 && maxnode < 1 { return EINVAL; }
    // do_get_mempolicy
    if flag_bits & !(MPOL_F_NODE | MPOL_F_ADDR | MPOL_F_MEMS_ALLOWED) != 0 { return EINVAL; }
    let p = match process::current_process() { Some(p) => p, None => return ESRCH };
    let (value, nodes): (i32, u64) = if flag_bits & MPOL_F_MEMS_ALLOWED != 0 {
        if flag_bits & (MPOL_F_NODE | MPOL_F_ADDR) != 0 { return EINVAL; }
        (0, ONLINE)
    } else {
        let (mode, policy_nodes) = if flag_bits & MPOL_F_ADDR != 0 {
            // Sin políticas por zona (no hay `mbind`), la de una dirección es la
            // por defecto; la dirección tiene que pertenecer al proceso.
            if !paging::pagina_del_proceso(p.cr3, addr) { return EFAULT; }
            (MPOL_DEFAULT, 0u64)
        } else {
            if addr != 0 { return EINVAL; }
            (p.mempol_mode, p.mempol_nodes)
        };
        let base = mode & !MPOL_MODE_FLAGS;
        let value = if flag_bits & MPOL_F_NODE != 0 {
            if flag_bits & MPOL_F_ADDR != 0 { 0 } // nodo de la página: el 0
            else if base == MPOL_INTERLEAVE || base == MPOL_WEIGHTED_INTERLEAVE { 0 } // siguiente del reparto
            else { return EINVAL; }
        } else { mode };
        let nodes = if base == MPOL_DEFAULT || base == MPOL_LOCAL { 0 } else { policy_nodes };
        (value, nodes)
    };
    if policy != 0 && paging::copy_to_user(policy, &value.to_ne_bytes()).is_err() { return EFAULT; }
    if nmask != 0 { return write_nodes(nmask, maxnode, nodes); }
    0
}

pub fn set_mempolicy_home_node(start: usize, len: usize, node: u64, flag_bits: u64) -> i32 {
    if start & (PAGE - 1) != 0 { return EINVAL; }
    if flag_bits != 0 { return EINVAL; }
    if node != 0 { return EINVAL; } // >= MAX_NUMNODES o sin memoria
    let len = len.wrapping_add(PAGE - 1) & !(PAGE - 1);
    let end = start.wrapping_add(len);
    if end < start { return EINVAL; }
    // Sólo afecta a zonas con política MPOL_BIND/PREFERRED_MANY de `mbind`, y
    // Linux salta las que no tienen política propia. Portix no tiene políticas
    // por zona: no hay nada que cambiar.
    0
}

/// `find_mm_struct` de Linux: pid 0 es el propio proceso; otro necesita el
/// mismo usuario real o ser root (PTRACE_MODE_READ_REALCREDS). Devuelve su CR3.
fn space_of(pid: i32) -> Result<u64, i32> {
    let (cr3, uid, euid) = match process::current_process() { Some(p) => (p.cr3, p.uid, p.euid), None => return Err(ESRCH) };
    if pid == 0 { return Ok(cr3); }
    if pid < 0 { return Err(ESRCH); }
    let target_value = match process::process_by_pid(pid as u64) {
        Some(t) if t.state != process::ProcessState::Dead && t.state != process::ProcessState::Zombie => t,
        _ => return Err(ESRCH),
    };
    if euid != 0 && target_value.uid != uid { return Err(EPERM); }
    if target_value.cr3 == 0 { return Err(EINVAL); } // hilo del núcleo
    Ok(target_value.cr3)
}

pub fn migrate_pages(pid: i32, maxnode: usize, old_ones: usize, new_ones: usize) -> i64 {
    if let Err(e) = read_nodes(old_ones, maxnode) { return e as i64; }
    let new_ones = match read_nodes(new_ones, maxnode) { Ok(n) => n, Err(e) => return e as i64 };
    if let Err(e) = space_of(pid) { return e as i64; }
    let euid = process::current_process().map(|p| p.euid).unwrap_or(1);
    // Nodos fuera de los permitidos: -EPERM sin CAP_SYS_NICE; con ella, -EINVAL
    // por no tener memoria.
    if !new_ones.within_online() { return if euid != 0 { EPERM as i64 } else { EINVAL as i64 }; }
    // Con un solo nodo todas las páginas ya están en él: 0 sin migrar.
    0
}

pub fn move_pages(pid: i32, count: usize, pages: usize, nodes: usize, state: usize, flag_bits: i32) -> i64 {
    if flag_bits & !(MPOL_MF_MOVE | MPOL_MF_MOVE_ALL) != 0 { return EINVAL as i64; }
    if flag_bits & MPOL_MF_MOVE_ALL != 0 {
        let euid = process::current_process().map(|p| p.euid).unwrap_or(1);
        if euid != 0 { return EPERM as i64; }
    }
    let cr3 = match space_of(pid) { Ok(c) => c, Err(e) => return e as i64 };
    // Por página: el nodo (0) si tiene marco, -ENOENT si es del proceso pero aún
    // no tiene página (reserva perezosa), -EFAULT si no pertenece al proceso.
    for i in 0..count {
        let mut b = [0u8; 8];
        if paging::copy_from_user(&mut b, pages.wrapping_add(i * 8), 8).is_err() { return EFAULT as i64; }
        let va = usize::from_ne_bytes(b);
        if nodes != 0 {
            let mut nb = [0u8; 4];
            if paging::copy_from_user(&mut nb, nodes.wrapping_add(i * 4), 4).is_err() { return EFAULT as i64; }
            if i32::from_ne_bytes(nb) != 0 { return ENODEV as i64; } // fuera de rango o sin memoria
        }
        let st: i32 = match paging::pte_cruda(cr3, va & !(PAGE - 1)) {
            Some(pte) if paging::es_perezosa(pte) => ENOENT,
            _ if paging::pagina_del_proceso(cr3, va) => 0,
            _ => EFAULT,
        };
        if paging::copy_to_user(state.wrapping_add(i * 4), &st.to_ne_bytes()).is_err() { return EFAULT as i64; }
    }
    0
}
