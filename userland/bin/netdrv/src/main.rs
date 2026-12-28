// userland/bin/netdrv/src/main.rs — Driver de red en Ring 3 (T-008, RFC-0021).
//
// Proceso reiniciable que toma el control del hardware de la NIC (e1000) delegado
// por el kernel. La pila de red (TCP/UDP/socket) y los anillos de descriptores
// viven en el kernel; el kernel le pide por IPC que escriba los doorbells de
// transmisión (REG_TDT) y recepción (REG_RDT) en el MMIO mapeado. Si el proceso
// muere, el supervisor del kernel lo relanza sin reiniciar.
//
// El hardware (mmio/irq/mac) NO se pasa por cmdline (empalme de argv inestable):
// el kernel lo envía como primer mensaje IPC (MSG_HW_INFO) al spawn. Este
// proceso lo recibe, mapea el MMIO y luego atiende los doorbells.
//
// Formato del buffer de sys_recv (ver kernel/src/ipc.rs recv):
//   buf[0..8]   = src_pid   (u64 LE)
//   buf[8..16]  = dst_pid   (u64 LE)
//   buf[16..24] = msg_type  (u64 LE, low byte en buf[16])
//   buf[24..]   = data (payload del mensaje)

#![no_std]
#![no_main]

use portix_rt::syscall::{sys_mmap_device, sys_net_driver_up, sys_recv};
use portix_rt::println;
use portix_rt::process::install_handler;
use core::sync::atomic::{AtomicBool, Ordering};

// Este proceso NO es el pid 1 (lo es /bin/init, T-162): un `kill` normal le
// llega por el veredicto ordinario. Instalamos manejador de SIGTERM para que
// ese `kill` lo termine de verdad: despierta el sys_recv bloqueante (T-190)
// y marca la bandera de salida. (El comentario anterior lo atribuía a la
// protección del pid 1, que no aplica aquí; T-008 cierre lo corrige.)
static SIGTERM_RECVIBDO: AtomicBool = AtomicBool::new(false);

extern "C" fn on_sigterm(_sig: u64) {
    SIGTERM_RECVIBDO.store(true, Ordering::SeqCst);
}

// Versión de este binario: la publica al arrancar y con ella se distingue
// una copia A de la B en la serie (el pid ya lo dice el proxy).
const DRIVER_VERSION: u32 = 1;

// Tipos de mensaje IPC del kernel -> driver (ver kernel/src/drivers/net/proxy.rs).
const MSG_HW_INFO: u8 = 4;     // kernel -> driver: mmio(8B) + irq(4B) + mac(6B).
const MSG_TX_DOORBELL: u8 = 2; // kernel -> driver: escribir REG_TDT = valor.
const MSG_RX_DOORBELL: u8 = 3; // kernel -> driver: escribir REG_RDT = valor.
const MSG_STATE: u8 = 5;       // kernel -> driver (candidato): versión (u32) + tails TDT/RDT vigentes.
const MSG_RETIRE: u8 = 6;      // kernel -> driver (viejo): relevo consumado, salir.

// Offset del payload dentro del buffer de sys_recv (header de 24 bytes).
const DATA_OFF: usize = 24;

// Registros MMIO del e1000 que el driver escribe (doorbells).
const REG_TDT: usize = 0x3818; // Transmit Descriptor Tail — advanced al enviar.
const REG_RDT: usize = 0x2818; // Receive Descriptor Tail — advanced al reclamar RX.

// Tamaño del mapeo MMIO (128 KiB, como el kernel; cubre todos los registros).
const MMIO_SIZE: usize = 0x20_000;

/// Escribe un u32 volátil en el MMIO mapeado (doorbell).
#[inline(always)]
unsafe fn mmio_write32(base: *mut u8, reg: usize, val: u32) {
    (base.add(reg) as *mut u32).write_volatile(val);
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    // Instala SIGTERM para que un `kill` termine al driver (despierta el
    // sys_recv bloqueante y sale del loop). Este proceso no es el pid 1.
    if install_handler(portix_rt::syscall::SIGTERM, on_sigterm).is_err() {
        println!("[netdrv] no se pudo instalar manejador SIGTERM");
    }

    let mut buf = [0u8; 64];

    // Primer mensaje: MSG_HW_INFO con mmio(8B LE) + irq(4B LE) + mac(6B).
    // Lo esperamos bloqueando (options=0). El supervisor lo envía al spawn.
    let n = sys_recv(buf.as_mut_ptr(), buf.len(), 0);
    if n < (DATA_OFF + 19) as i64 {
        println!("[netdrv] sin MSG_HW_INFO al arrancar (n={}); saliendo", n);
        return 1;
    }
    let typ = buf[DATA_OFF];
    if typ != MSG_HW_INFO {
        println!("[netdrv] primer mensaje no es HW_INFO ({}); saliendo", typ);
        return 1;
    }
    // payload: [0]=tipo, [1..9]=mmio u64 LE, [9..13]=irq u32 LE, [13..19]=mac.
    let d = DATA_OFF;
    let mmio_phys = u64::from_le_bytes([
        buf[d + 1], buf[d + 2], buf[d + 3], buf[d + 4], buf[d + 5], buf[d + 6], buf[d + 7], buf[d + 8],
    ]) as usize;
    let irq = u32::from_le_bytes([buf[d + 9], buf[d + 10], buf[d + 11], buf[d + 12]]);
    let _mac = [buf[d + 13], buf[d + 14], buf[d + 15], buf[d + 16], buf[d + 17], buf[d + 18]];

    println!("[netdrv] driver Ring 3 arranca (version {}); mmio phys 0x{:x} irq {}", DRIVER_VERSION, mmio_phys, irq);

    // Mapear el MMIO del NIC en el espacio de usuario (concesión del kernel).
    let vaddr = sys_mmap_device(mmio_phys, MMIO_SIZE);
    if vaddr < 0 {
        println!("[netdrv] mmap_device fallido ({}): sin concesión MMIO; saliendo", vaddr);
        return 1;
    }
    let mmio = vaddr as *mut u8;
    println!("[netdrv] MMIO mapeado en 0x{:x}", mmio as usize);

    // [T-008 cierre] Acuse al supervisor: el MMIO ya está mapeado y este
    // proceso puede atender doorbells. Solo con este aviso el proxy del
    // kernel delega (antes se activaba al lanzar el proceso, cuando el
    // driver aún no había mapeado nada — y tras un relanzamiento, nunca).
    // Si el acuse se rechaza, salimos: mejor el polling del kernel que un
    // driver que recibe doorbells y no puede escribirlos.
    let up = sys_net_driver_up();
    if up != 0 {
        println!("[netdrv] SYS_NET_DRIVER_UP rechazado ({}); saliendo", up);
        return 1;
    }
    println!("[netdrv] control del hardware tomado (aviso aceptado)");
    loop {
        // SIGTERM recebido: el manejador despertó el recv bloqueante; salimos.
        if SIGTERM_RECVIBDO.load(Ordering::SeqCst) {
            println!("[netdrv] SIGTERM recebido; saliendo");
            return 0;
        }
        let n = sys_recv(buf.as_mut_ptr(), buf.len(), 0); // 0 = esperar (bloquea)
        if n <= 0 {
            if n < 0 { // error real
                println!("[netdrv] recv error {}; saliendo", n);
                return 1;
            }
            continue; // sin mensaje (NOWAIT o señal): reintentar
        }
        let typ = buf[DATA_OFF];
        let val = u32::from_le_bytes([buf[DATA_OFF + 1], buf[DATA_OFF + 2], buf[DATA_OFF + 3], buf[DATA_OFF + 4]]);
        if typ == MSG_RETIRE {
            // [T-145] El relevo se consumó: el candidato ya atiende el
            // hardware. Salida limpia (el supervisor nos da por relevados).
            println!("[netdrv] relevo consumado; saliendo");
            return 0;
        }
        unsafe {
            if typ == MSG_TX_DOORBELL {
                mmio_write32(mmio, REG_TDT, val);
            } else if typ == MSG_RX_DOORBELL {
                mmio_write32(mmio, REG_RDT, val);
            } else if typ == MSG_STATE {
                // [T-145] Traspaso de estado del relevo: versión del canal y
                // tails vigentes. Escribirlos aquí (antes de avisar) prueba
                // que el candidato tomó el estado; son los mismos valores
                // que el vivo ya dejó en los registros.
                let ver = val;
                let tdt = u32::from_le_bytes([buf[DATA_OFF + 5], buf[DATA_OFF + 6], buf[DATA_OFF + 7], buf[DATA_OFF + 8]]);
                let rdt = u32::from_le_bytes([buf[DATA_OFF + 9], buf[DATA_OFF + 10], buf[DATA_OFF + 11], buf[DATA_OFF + 12]]);
                mmio_write32(mmio, REG_TDT, tdt);
                mmio_write32(mmio, REG_RDT, rdt);
                println!("[netdrv] estado de relevo v{} aplicado (tdt {} rdt {})", ver, tdt, rdt);
            }
        }
    }
}
