//! [T-253, RFC-0004 etapa A] TEST 5041: una respuesta DNS falsa se rechaza.
//!
//! Un hijo hace de servidor DNS falso en 127.0.0.1:53999 y responde tres
//! veces a `portix_rt::net::dns_query_port` (el resolutor de la biblioteca):
//! 1) con otro identificador, 2) con el identificador bueno pero otra
//! pregunta, 3) bien del todo. Las dos primeras tienen que dar `None` y la
//! tercera, el registro A ofrecido. El mismo criterio (id al azar del
//! CSPRNG, puerto de origen efímero al azar y validación de servidor,
//! identificador y pregunta) va aplicado en el resolutor del núcleo
//! (`net/dns.rs`) y en curl; este camino es el ejercitable desde la suite.
//!
//! Antes de T-253 curl preguntaba siempre con id 0x1337 y el núcleo con uno
//! secuencial desde 0x1234 y puerto fijo: una respuesta falsa solo tenía
//! que acertar el puerto.

use crate::*;

pub(crate) fn run() {
    use portix_rt::syscall as sc;

    let mut pr = [0i32; 2];
    let mut f = 0i32;
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 {
        f |= 1;
    }
    let child = sc::sys_fork();
    if child == 0 {
        let _ = sc::sys_close(pr[0]);
        let sock = match portix_rt::net::UdpSocket::bind([0, 0, 0, 0], 53999) {
            Ok(s) => s,
            Err(_) => sc::sys_exit(3),
        };
        let _ = sc::sys_write(pr[1], [1u8].as_ptr(), 1); // ya escucho: el padre puede preguntar
        let mut mode = 0u32;
        loop {
            let mut q = [0u8; 512];
            let (n, src, sport) = match sock.recv_from(&mut q) {
                Ok(v) => v,
                Err(_) => break,
            };
            if n < 12 {
                break;
            }
            // La pregunta tal cual llega (nombre + tipo/clase), para copiarla.
            let mut off = 12usize;
            while off < n && q[off] != 0 {
                off += 1 + q[off] as usize;
            }
            let qend = (off + 5).min(n);
            let mut id = [q[0], q[1]];
            if mode == 0 {
                id[0] ^= 0xFF; // identificador falso [T-253]
                id[1] ^= 0xFF;
            }
            let mut r: Vec<u8> = Vec::new();
            r.extend_from_slice(&id);
            r.extend_from_slice(&[0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0]); // QR, RD, RA; qd=1, an=1
            if mode == 1 {
                // Pregunta distinta: la primera letra del primer nombre, cambiada.
                let mut bad = q[12..qend].to_vec();
                if bad.len() > 2 {
                    bad[1] = if bad[1] != b'x' { b'x' } else { b'y' };
                }
                r.extend_from_slice(&bad);
            } else {
                r.extend_from_slice(&q[12..qend]);
            }
            // Respuesta A -> 1.2.3.4 (nombre por compresión a la pregunta).
            r.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 1, 2, 3, 4]);
            let _ = sock.send_to(&r, src, sport);
            mode += 1;
            if mode >= 3 {
                break;
            }
        }
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(pr[1]);
    let mut go = [0u8; 1];
    let _ = sc::sys_read(pr[0], go.as_mut_ptr(), 1);
    let server = [127, 0, 0, 1];
    // 1) Otro identificador: rechazada aunque el registro sea «bueno».
    if portix_rt::net::dns_query_port("example.test", server, 53999).is_some() {
        f |= 2;
    }
    // 2) Mismo identificador, otra pregunta: rechazada.
    if portix_rt::net::dns_query_port("example.test", server, 53999).is_some() {
        f |= 4;
    }
    // 3) Bien del todo: se acepta y trae el A ofrecido.
    if portix_rt::net::dns_query_port("example.test", server, 53999) != Some([1, 2, 3, 4]) {
        f |= 8;
    }
    if child > 0 {
        let mut st = 0i32;
        let _ = sc::sys_waitpid(child as i32, &mut st, 0);
    }
    let _ = sc::sys_close(pr[0]);

    if f == 0 {
        println!("[TEST 5041] una respuesta DNS falsa se rechaza: con otro identificador y con otra pregunta el resolutor da None, y con la respuesta correcta a la consulta (id al azar, servidor exacto, misma pregunta) acepta el registro (T-253)");
    } else {
        println!("[TEST 5041] FAIL: bits=0x{:x} (1 pipe, 2 id falso aceptado, 4 pregunta falsa aceptada, 8 respuesta buena rechazada o distinta)", f);
    }
}
