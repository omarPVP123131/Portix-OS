//! [T-152, RFC-0004] TEST 5038: `setuid`/`setgid` (Linux 105/106) con la
//! semántica de Linux, ejercitados desde un binario de Linux
//! (`/bin/abi-linux posix 5038/5039`).
//!
//! - Sin privilegio (la sonda se baja primero a 1001/1002 con
//!   setresuid/setresgid): `setuid`/`setgid` al propio id real devuelven 0
//!   y solo mueven el efectivo; a otro id (9999), -EPERM y nada cambia.
//! - Con euid 0: cambian el id real, el efectivo y el guardado, así que
//!   después no se puede volver a root (-EPERM).
//!
//! Antes de T-152 los números 105/106 no existían en la tabla de Linux y
//! cualquier programa Linux que los usara recibía ENOSYS.

use crate::*;

pub(crate) fn run() {
    let a = linux_probe("5038", &[]);
    let b = linux_probe("5039", &[]);
    let user_ok = a.get("dropped") == 0
        && a.get("uid") == 1001
        && a.get("gid") == 1002
        && a.get("setuid_self") == 0
        && a.get("euid1") == 1001
        && a.get("setuid_other") == -1
        && a.get("euid2") == 1001
        && a.get("setgid_self") == 0
        && a.get("egid1") == 1002
        && a.get("setgid_other") == -1
        && a.get("egid2") == 1002;
    let root_ok = if b.get("euid0") == 0 {
        b.get("setgid_other") == 0
            && b.get("gid1") == 9999
            && b.get("egid1") == 9999
            && b.get("setuid_other") == 0
            && b.get("uid1") == 9999
            && b.get("euid1") == 9999
            && b.get("setuid_back") == -1
            && b.get("euid2") == 9999
    } else {
        // La suite corre como root a esta altura; si algún día no, la sonda
        // de root se salta entera y solo queda la de sin privilegio.
        b.get("setgid_other") == -2 && b.get("setuid_other") == -2
    };
    if user_ok && root_ok {
        println!("[TEST 5038] setuid/setgid de Linux (105/106) con semantica de Linux: sin privilegio solo al id real y solo el efectivo (otro id: EPERM); con euid 0 cambian real, efectivo y guardado y no se puede volver (probado desde /bin/abi-linux)");
    } else {
        println!(
            "[TEST 5038] FAIL: sin privilegio: euid0={} dropped={} uid={} gid={} setuid_self={} euid1={} setuid_other={} euid2={} setgid_self={} egid1={} setgid_other={} egid2={}; root: euid0={} setgid_other={} gid1={} egid1={} setuid_other={} uid1={} euid1={} setuid_back={} euid2={}",
            a.get("euid0"),
            a.get("dropped"),
            a.get("uid"),
            a.get("gid"),
            a.get("setuid_self"),
            a.get("euid1"),
            a.get("setuid_other"),
            a.get("euid2"),
            a.get("setgid_self"),
            a.get("egid1"),
            a.get("setgid_other"),
            a.get("egid2"),
            b.get("euid0"),
            b.get("setgid_other"),
            b.get("gid1"),
            b.get("egid1"),
            b.get("setuid_other"),
            b.get("uid1"),
            b.get("euid1"),
            b.get("setuid_back"),
            b.get("euid2")
        );
    }
}
