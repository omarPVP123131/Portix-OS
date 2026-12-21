// userland/bin/portix-bus/src/main.rs — Bus de sesion D-Bus real.
//
// POR QUE EXISTE ESTO
// -------------------
// `pkg deb-add dbus` ya instala el daemon OFICIAL de Debian, y al ejecutarlo a
// mano (medido, ver docs/historico/DBUS_TRABAJO.md) arranca, crea el nodo
// /tmp/dbus-0 con el S_IFSOCK real y responde con su direccion. Lo unico que
// no puede hacer es quedarse vivo sin bloquear la consola: `run` es sincrono y
// el daemon no termina nunca.
//
// Este lanzador hace exactamente lo que hace `dbus-launch` en Debian: fork(),
// setsid(), tie de los tres descriptores a /dev/null y execve del daemon. No
// reimplementa ningun protocolo ni toca el binario: el bus sigue siendo el
// dbus-daemon 1.16.2 oficial de trixie.
//
// USO
//   portix-bus                 arranca el bus en /tmp/dbus-0
//   portix-bus --busca         solo comprueba si ya hay bus (rc 0 si hay)
//   portix-bus --ruta /tmp/x   cambia la direccion

#![no_std]
#![no_main]

extern crate alloc;

use portix_rt::syscall;
use portix_rt::env::getenv;

const O_RDWR: u32 = 2;
const DEFAULT_PATH: &[u8] = b"/tmp/dbus-0\0";
const DAEMON: &[u8] = b"/usr/bin/dbus-daemon\0";
const LOG_DAEMON: &[u8] = b"/tmp/dbus-daemon.log\0";

fn write_fd(fd: i32, text: &[u8]) {
    let _ = syscall::sys_write(fd, text.as_ptr(), text.len());
}

fn write_line(text: &[u8]) {
    write_fd(1, text);
    write_fd(1, b"\n");
}

/// argv/envp construidos en el stack: portix-rt pasa punteros a la syscall.
fn start_daemon(path: &[u8]) -> i64 {
    // "unix:path=<ruta>" sin NUL final; el buffer es local y vive hasta execve.
    let mut dir = [0u8; 96];
    let prefix = b"unix:path=";
    dir[..prefix.len()].copy_from_slice(prefix);
    dir[prefix.len()..prefix.len() + path.len()].copy_from_slice(path);
    dir[prefix.len() + path.len()] = 0;

    let pid = syscall::sys_fork();
    if pid < 0 {
        write_line(b"[BUS-FAIL] fork");
        return -1;
    }
    if pid > 0 {
        write_line(b"[BUS] dbus-daemon lanzado en segundo plano");
        return pid;
    }

    // ── hijo ──
    let _ = syscall::sys_setsid();
    // Sin tty: la consola no debe quedarse esperando a un proceso eterno.
    // stdin a /dev/null; stdout y stderr a un fichero. El daemon calla sus
    // errores en /dev/null y entonces no hay forma de saber por que no
    // responde: con el log en /tmp se lee con `run cat` desde la consola.
    let devnull = syscall::sys_open(b"/dev/null\0".as_ptr(), O_RDWR);
    if devnull >= 0 {
        let _ = syscall::sys_dup2(devnull as i32, 0);
        if devnull > 2 {
            let _ = syscall::sys_close(devnull as i32);
        }
    }
    let log = syscall::sys_open(LOG_DAEMON.as_ptr(), 0o1 | 0o100 | 0o1000 /* O_WRONLY|O_CREAT|O_TRUNC */);
    if log >= 0 {
        let _ = syscall::sys_dup2(log as i32, 1);
        let _ = syscall::sys_dup2(log as i32, 2);
        if log > 2 {
            let _ = syscall::sys_close(log as i32);
        }
    }

    let argv: [*const u8; 9] = [
        DAEMON.as_ptr(),                                  // argv[0]
        b"--session\0".as_ptr(),
        b"--address\0".as_ptr(),
        dir.as_ptr(),
        b"--nofork\0".as_ptr(),
        b"--nopidfile\0".as_ptr(),
        b"--syslog\0".as_ptr(),
        core::ptr::null(),
        core::ptr::null(),
    ];
    // Un unico env: el daemon hereda el resto del arranque si lo necesita.
    let envp: [*const u8; 2] = [
        b"DBUS_VERBOSE=0\0".as_ptr(),
        core::ptr::null(),
    ];
    let rc = syscall::sys_execve(DAEMON.as_ptr(), argv.as_ptr() as *const u8,
                                 envp.as_ptr() as *const u8);
    // Solo se llega aqui si execve fallo.
    write_line(b"[BUS-FAIL] execve /usr/bin/dbus-daemon");
    let _ = rc;
    syscall::sys_exit(127);
}


// ── machine-id ────────────────────────────────────────────────────────────
// dbus-daemon se niega a arrancar sin identidad de maquina. El binario
// `machine-id` ya sabe derivarla (de la MAC, FNV-1a) y es idempotente, pero
// aqui se comprueba ANTES de lanzar el daemon para que el orden no dependa de
// que alguien se acuerde de ejecutarlo a mano.
const ETC_PATH: &[u8] = b"/etc/machine-id\0";

fn machine_id_is_valid(text: &[u8]) -> bool {
    let s = match core::str::from_utf8(text) { Ok(s) => s.trim(), Err(_) => return false };
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && s.bytes().any(|b| b != b'0')
}

fn ensure_machine_id() -> bool {
    let fd = syscall::sys_open(ETC_PATH.as_ptr(), 0 /* O_RDONLY */);
    if fd >= 0 {
        let mut buf = [0u8; 64];
        let n = syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len());
        let _ = syscall::sys_close(fd as i32);
        if n > 0 && machine_id_is_valid(&buf[..n as usize]) {
            write_line(b"[BUS] machine-id presente y valido");
            return true;
        }
    }
    write_line(b"[BUS] machine-id ausente: ejecutando /bin/machine-id");
    let pid = syscall::sys_fork();
    if pid == 0 {
        let argv: [*const u8; 2] = [b"machine-id\0".as_ptr(), core::ptr::null()];
        let _ = syscall::sys_execve(b"/bin/machine-id\0".as_ptr(), argv.as_ptr() as *const u8,
                                    core::ptr::null());
        syscall::sys_exit(127);
    }
    if pid > 0 { let mut st = 0i32; let _ = syscall::sys_waitpid(pid as i32, &mut st, 0); }
    let fd = syscall::sys_open(ETC_PATH.as_ptr(), 0);
    if fd < 0 { return false; }
    let mut buf = [0u8; 64];
    let n = syscall::sys_read(fd as i32, buf.as_mut_ptr(), buf.len());
    let _ = syscall::sys_close(fd as i32);
    n > 0 && machine_id_is_valid(&buf[..n as usize])
}

/// Comprueba que el nodo del socket existe (st_size != 0 en el VFS) y que
/// admite conexion. Devuelve 0 si hay bus.
fn bus_exists(path: &[u8]) -> bool {
    let mut sock_path = [0u8; 96];
    sock_path[..path.len()].copy_from_slice(path);
    sock_path[path.len()] = 0;
    let fd = syscall::sys_socket(1 /* AF_UNIX */, 1 /* SOCK_STREAM */, 0);
    if fd < 0 {
        return false;
    }
    // struct sockaddr_un { u16 family; [u8; 108] path; }
    let mut sa = [0u8; 110];
    sa[0..2].copy_from_slice(&1u16.to_ne_bytes());
    sa[2..2 + path.len()].copy_from_slice(path);
    let rc = syscall::sys_connect(fd as i32, sa.as_ptr() as *const u8, (2 + path.len()) as u32);
    let _ = syscall::sys_close(fd as i32);
    rc == 0
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let mut path: &[u8] = &DEFAULT_PATH[..DEFAULT_PATH.len() - 1];
    let mut check_only = false;
    let mut export = false;
    let args = unsafe { core::slice::from_raw_parts(argv, argc as usize) };
    let mut i = 1usize;
    while i < args.len() {
        let a = unsafe { cstr(args[i]) };
        if a == b"--busca" {
            check_only = true;
        } else if a == b"--export" {
            export = true;
        } else if a == b"--ruta" && i + 1 < args.len() {
            i += 1;
            path = unsafe { cstr(args[i]) };
        }
        i += 1;
    }

    if bus_exists(path) {
        write_line(b"[BUS] bus de sesion ya activo");
        if getenv("DBUS_SESSION_BUS_ADDRESS").is_some() {
            write_line(b"[BUS-ENV] DBUS_SESSION_BUS_ADDRESS ya presente en el entorno");
        } else {
            write_line(b"[BUS-ENV] DBUS_SESSION_BUS_ADDRESS ausente en este proceso");
        }
        return 0;
    }
    if check_only {
        write_line(b"[BUS] no hay bus de sesion");
        return 1;
    }

    if !ensure_machine_id() {
        write_line(b"[BUS-FAIL] no hay machine-id valido; dbus no puede arrancar");
        return 1;
    }
    write_line(b"[BUS] arrancando dbus-daemon oficial (Debian 1.16.2)");
    let pid = start_daemon(path);
    if pid < 0 {
        return 1;
    }
    // Espera activa corta a que el nodo acepte conexiones.
    let mut attempts = 0;
    while attempts < 200 {
        if bus_exists(path) {
            write_line(b"[BUS-OK] bus de sesion escuchando en el socket");
            let mut announcement = [0u8; 128];
            let pref = b"[BUS-ENV] DBUS_SESSION_BUS_ADDRESS=unix:path=";
            announcement[..pref.len()].copy_from_slice(pref);
            announcement[pref.len()..pref.len() + path.len()].copy_from_slice(path);
            write_fd(1, &announcement[..pref.len() + path.len()]);
            write_fd(1, b"\n");
            let _ = export;
            return 0;
        }
        // 50 ms por vuelta.
        let ts = syscall::Timespec { tv_sec: 0, tv_nsec: 50_000_000 };
        let mut rest = syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let _ = syscall::sys_nanosleep(&ts, &mut rest);
        attempts += 1;
    }
    write_line(b"[BUS-FAIL] el socket no acepta conexiones");
    1
}

unsafe fn cstr(p: *const u8) -> &'static [u8] {
    let mut n = 0usize;
    while *p.add(n) != 0 && n < 256 {
        n += 1;
    }
    core::slice::from_raw_parts(p, n)
}
