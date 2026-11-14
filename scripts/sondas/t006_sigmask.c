/* T-006: rt_sigprocmask / rt_sigpending / rt_sigtimedwait y pselect6.
 * Sólo syscalls Linux x86-64: el mismo ELF estático puede correr en Linux y
 * en Portix, sin libc ni ABI nativa. Los casos individuales permiten controles
 * negativos independientes sobre el kernel anterior. */
typedef unsigned long u64;
typedef unsigned int u32;
struct timespec64 { long sec, nsec; };
struct sigarg { u64 ptr, size; };

static long sc6(long n, long a, long b, long c, long d, long e, long f) {
    register long r10 __asm__("r10") = d, r8 __asm__("r8") = e, r9 __asm__("r9") = f;
    long r;
    __asm__ volatile("syscall" : "=a"(r) : "a"(n), "D"(a), "S"(b), "d"(c),
                     "r"(r10), "r"(r8), "r"(r9) : "rcx", "r11", "memory");
    return r;
}
static void msg(const char *s) {
    u64 n = 0; while (s[n]) n++;
    sc6(1, 1, (long)s, n, 0, 0, 0);
}
__attribute__((noreturn)) static void done(int code) {
    sc6(60, code, 0, 0, 0, 0, 0);
    for (;;) {}
}
static int same(const char *a, const char *b) {
    while (*a && *a == *b) { a++; b++; }
    return *a == *b;
}
static long mask_call(int how, const u64 *set, u64 *old, long size) {
    return sc6(14, how, (long)set, (long)old, size, 0, 0);
}
static long pending_call(u64 *set, long size) {
    return sc6(127, (long)set, size, 0, 0, 0, 0);
}
static long timed_call(const u64 *set, void *info, struct timespec64 *ts, long size) {
    return sc6(128, (long)set, (long)info, (long)ts, size, 0, 0);
}
static long now_ns(void) {
    struct timespec64 ts = {0, 0};
    if (sc6(228, 1, (long)&ts, 0, 0, 0, 0) != 0) return -1;
    return ts.sec * 1000000000L + ts.nsec;
}
#define FAIL(code, marker) do { msg(marker "\n"); return code; } while (0)
#define CHECK(cond, code, marker) do { if (!(cond)) FAIL(code, marker); } while (0)

static int test_sizes(void) {
    u64 zero = 0, out = 0;
    CHECK(mask_call(2, 0, 0, 7) == -22 && mask_call(2, 0, 0, 16) == -22,
          41, "[T006-SIGMASK-SIZE-FAIL] sigsetsize");
    CHECK(mask_call(2, (const u64 *)1, 0, 8) == -14 &&
          mask_call(2, 0, (u64 *)1, 8) == -14,
          41, "[T006-SIGMASK-SIZE-FAIL] EFAULT");
    CHECK(mask_call(99, &zero, 0, 8) == -22 && mask_call(99, 0, &out, 8) == 0,
          41, "[T006-SIGMASK-SIZE-FAIL] how");
    msg("[T006-SIGMASK-SIZE-PASS] size=1 efault=1 how=1\n");
    return 0;
}

static int test_masks(void) {
    const u64 hup = 1UL, usr1 = 1UL << 9, usr2 = 1UL << 11, term = 1UL << 14;
    const u64 high = 1UL << 62; /* señal 63: último bit representable en Portix */
    const u64 unmaskable = (1UL << 8) | (1UL << 18); /* SIGKILL/SIGSTOP */
    u64 saved = 0, zero = 0, set, observed = 0, old = ~0UL;
    CHECK(mask_call(2, 0, &saved, 8) == 0 && mask_call(2, &zero, 0, 8) == 0,
          42, "[T006-SIGMASK-MASK-FAIL] preparar");
    set = hup | usr1 | usr2 | high;
    CHECK(mask_call(2, &set, &old, 8) == 0 && old == 0 &&
          mask_call(2, 0, &observed, 8) == 0 && observed == set,
          42, "[T006-SIGMASK-MASK-FAIL] bits Linux set/query");
    CHECK(mask_call(0, &term, &old, 8) == 0 && old == set,
          42, "[T006-SIGMASK-MASK-FAIL] SIG_BLOCK/old");
    set |= term;
    CHECK(mask_call(1, &usr2, &old, 8) == 0 && old == set,
          42, "[T006-SIGMASK-MASK-FAIL] SIG_UNBLOCK/old");
    set &= ~usr2; observed = 0;
    CHECK(mask_call(2, 0, &observed, 8) == 0 && observed == set,
          42, "[T006-SIGMASK-MASK-FAIL] bloqueo acumulado");
    CHECK(mask_call(2, &unmaskable, 0, 8) == 0 &&
          mask_call(2, 0, &observed, 8) == 0 && observed == 0,
          42, "[T006-SIGMASK-MASK-FAIL] SIGKILL/SIGSTOP");
    CHECK(mask_call(2, &saved, 0, 8) == 0, 42, "[T006-SIGMASK-MASK-FAIL] restaurar");
    msg("[T006-SIGMASK-MASK-PASS] bits=1 high63=1 block=1 unblock=1 unmaskable=1\n");
    return 0;
}

static int test_pending(void) {
    u64 pending = ~0UL;
    CHECK(pending_call(&pending, 8) == 0 && pending == 0,
          43, "[T006-SIGMASK-PENDING-FAIL] argumento y valor");
    /* Linux acepta tamaños de 0 a 8 y copia exactamente esa cantidad. */
    pending = ~0UL;
    CHECK(pending_call(&pending, 7) == 0 && pending == 0xff00000000000000UL &&
          pending_call((u64 *)1, 0) == 0 && pending_call(&pending, 9) == -22 &&
          pending_call((u64 *)1, 8) == -14,
          43, "[T006-SIGMASK-PENDING-FAIL] size/EFAULT");
    msg("[T006-SIGMASK-PENDING-PASS] argumento=1 parcial=1 size=1 efault=1\n");
    return 0;
}

static int test_timed(void) {
    u64 empty = 0;
    struct timespec64 ts = {0, 0};
    CHECK(timed_call(&empty, 0, &ts, 8) == -11,
          44, "[T006-SIGMASK-TIMED-FAIL] Linux nr128/EAGAIN");
    CHECK(timed_call(&empty, 0, &ts, 7) == -22 &&
          timed_call((const u64 *)1, 0, &ts, 8) == -14,
          44, "[T006-SIGMASK-TIMED-FAIL] size/EFAULT");
    const u64 usr1 = 1UL << 9;
    ts.sec = 0; ts.nsec = 40000000;
    long begin = now_ns();
    long rc = timed_call(&usr1, 0, &ts, 8), end = now_ns();
    CHECK(rc == -11 && begin >= 0 && end - begin >= 20000000L && end - begin < 3000000000L,
          44, "[T006-SIGMASK-TIMED-FAIL] timeout real");
    msg("[T006-SIGMASK-TIMED-PASS] nr128=1 eagain=1 timeout=1 size=1 efault=1\n");
    return 0;
}

static int test_interaction(void) {
    const u64 usr1 = 1UL << 9, term = 1UL << 14;
    u64 saved = 0, set = usr1 | term, pending = 0, observed = 0;
    CHECK(mask_call(2, 0, &saved, 8) == 0 && mask_call(2, &set, 0, 8) == 0 &&
          mask_call(2, 0, &observed, 8) == 0 && observed == set,
          45, "[T006-SIGMASK-INTERACT-FAIL] bloqueo previo");
    long self = sc6(39, 0, 0, 0, 0, 0, 0);
    CHECK(self > 0 && sc6(62, self, 10, 0, 0, 0, 0) == 0,
          45, "[T006-SIGMASK-INTERACT-FAIL] kill SIGUSR1");
    CHECK(pending_call(&pending, 8) == 0 && (pending & usr1),
          45, "[T006-SIGMASK-INTERACT-FAIL] senal pendiente Linux");
    u64 partial = ~0UL;
    CHECK(pending_call(&partial, 1) == 0 && partial == 0xffffffffffffff00UL,
          45, "[T006-SIGMASK-INTERACT-FAIL] pending parcial 1");
    partial = ~0UL;
    CHECK(pending_call(&partial, 2) == 0 && partial == (0xffffffffffff0000UL | usr1),
          45, "[T006-SIGMASK-INTERACT-FAIL] pending parcial 2");
    struct timespec64 wait = {0, 40000000};
    struct sigarg arg = {(u64)&usr1, 8};
    CHECK(sc6(270, 0, 0, 0, 0, (long)&wait, (long)&arg) == 0,
          45, "[T006-SIGMASK-INTERACT-FAIL] pselect bloqueado");
    observed = pending = 0;
    CHECK(mask_call(2, 0, &observed, 8) == 0 && observed == set &&
          pending_call(&pending, 8) == 0 && (pending & usr1),
          45, "[T006-SIGMASK-INTERACT-FAIL] restauracion/pending");
    u64 info[16] = {0};
    struct timespec64 zero = {0, 0};
    CHECK(timed_call(&usr1, info, &zero, 8) == 10 && (u32)info[0] == 10,
          45, "[T006-SIGMASK-INTERACT-FAIL] sigtimedwait/siginfo");
    pending = ~0UL;
    CHECK(pending_call(&pending, 8) == 0 && !(pending & usr1) &&
          mask_call(2, 0, &observed, 8) == 0 && observed == set,
          45, "[T006-SIGMASK-INTERACT-FAIL] consumir sin alterar mascara");

    long child = sc6(57, 0, 0, 0, 0, 0, 0);
    CHECK(child >= 0, 45, "[T006-SIGMASK-INTERACT-FAIL] fork");
    if (child == 0) {
        struct timespec64 delay = {0, 80000000};
        if (sc6(35, (long)&delay, 0, 0, 0, 0, 0) != 0 ||
            sc6(62, self, 10, 0, 0, 0, 0) != 0) done(90);
        done(0);
    }
    struct timespec64 deadline = {2, 0};
    for (int i = 0; i < 16; i++) info[i] = 0;
    long begin = now_ns();
    long rc = timed_call(&usr1, info, &deadline, 8), end = now_ns();
    CHECK(rc == 10 && (u32)info[0] == 10 && (u32)info[2] == (u32)child &&
          begin >= 0 && end - begin >= 30000000L && end - begin < 3000000000L,
          45, "[T006-SIGMASK-INTERACT-FAIL] espera y despertar desde hijo");
    int status = -1;
    CHECK(sc6(61, child, (long)&status, 0, 0, 0, 0) == child && status == 0,
          45, "[T006-SIGMASK-INTERACT-FAIL] wait hijo");
    CHECK(mask_call(2, &saved, 0, 8) == 0, 45, "[T006-SIGMASK-INTERACT-FAIL] restaurar");
    msg("[T006-SIGMASK-INTERACT-PASS] kill=1 pending=1 pselect=1 wait=1 wake=1 siginfo=1 restore=1\n");
    return 0;
}

/* Mismos casos en Linux y Portix: conservar el bit 64 en máscaras NO prueba
 * que Portix pueda generar/entregar la señal. También comprueba el caso real
 * de una máscara completa usada por glibc durante fork. */
static int test_mask64(void) {
    const u64 high = 1UL << 63, low = 1UL << 9;
    const u64 unmaskable = (1UL << 8) | (1UL << 18);
    u64 saved = 0, observed = 0, old = 0, value = high;
    CHECK(mask_call(2, 0, &saved, 8) == 0 &&
          mask_call(2, &value, &old, 8) == 0 && old == saved &&
          mask_call(2, 0, &observed, 8) == 0 && observed == high,
          47, "[T006-SIGMASK-MASK64-FAIL] set/query");
    CHECK(mask_call(0, &low, &old, 8) == 0 && old == high &&
          mask_call(2, 0, &observed, 8) == 0 && observed == (high | low) &&
          mask_call(1, &high, &old, 8) == 0 && old == (high | low) &&
          mask_call(2, 0, &observed, 8) == 0 && observed == low,
          47, "[T006-SIGMASK-MASK64-FAIL] block/unblock");
    /* set y oldset pueden ser el mismo puntero: deben leerse antes de escribir. */
    value = high | low;
    CHECK(mask_call(2, &value, &value, 8) == 0 && value == low &&
          mask_call(2, 0, &observed, 8) == 0 && observed == (high | low),
          47, "[T006-SIGMASK-MASK64-FAIL] alias");
    value = ~0UL;
    const u64 full = value & ~unmaskable;
    CHECK(mask_call(2, &value, &old, 8) == 0 && old == (high | low) &&
          mask_call(2, 0, &observed, 8) == 0 && observed == full,
          47, "[T006-SIGMASK-MASK64-FAIL] mascara completa");
    struct timespec64 zero = {0, 0};
    struct sigarg arg = {(u64)&high, 8};
    CHECK(sc6(270, 0, 0, 0, 0, (long)&zero, (long)&arg) == 0 &&
          mask_call(2, 0, &observed, 8) == 0 && observed == full,
          47, "[T006-SIGMASK-MASK64-FAIL] pselect/restauracion");
    long child = sc6(57, 0, 0, 0, 0, 0, 0);
    CHECK(child >= 0, 47, "[T006-SIGMASK-MASK64-FAIL] fork");
    if (child == 0) {
        u64 inherited = 0;
        done(mask_call(2, 0, &inherited, 8) == 0 && inherited == full ? 0 : 91);
    }
    int status = -1;
    CHECK(sc6(61, child, (long)&status, 0, 0, 0, 0) == child && status == 0 &&
          mask_call(2, 0, &observed, 8) == 0 && observed == full &&
          mask_call(2, &saved, 0, 8) == 0,
          47, "[T006-SIGMASK-MASK64-FAIL] fork/restaurar");
    msg("[T006-SIGMASK-MASK64-PASS] set=1 block=1 alias=1 all=1 pselect=1 fork=1 restore=1\n");
    return 0;
}

/* Una señal fuera de rango debe ser EINVAL, no confundirse con ESRCH. */
static int test_bad_signal(void) {
    long self = sc6(39, 0, 0, 0, 0, 0, 0);
    CHECK(self > 0 && sc6(62, self, 65, 0, 0, 0, 0) == -22,
          48, "[T006-SIGMASK-BADSIG-FAIL] kill 65");
    CHECK(sc6(200, self, 65, 0, 0, 0, 0) == -22 &&
          sc6(234, self, self, 65, 0, 0, 0) == -22,
          48, "[T006-SIGMASK-BADSIG-FAIL] tkill/tgkill 65");
    msg("[T006-SIGMASK-BADSIG-PASS] kill=1 tkill=1 tgkill=1 einval=1\n");
    return 0;
}

/* Límite exclusivo de Portix: la máscara 64 se conserva, pero rt_sigtimedwait
 * y tgkill aún rechazan su uso. No ejecutar este caso como prueba Linux. */
static int test_portix64(void) {
    u64 high = 1UL << 63;
    struct timespec64 zero = {0, 0};
    long self = sc6(39, 0, 0, 0, 0, 0, 0);
    CHECK(self > 0 && timed_call(&high, 0, &zero, 8) == -22 &&
          sc6(234, self, self, 64, 0, 0, 0) == -22,
          46, "[T006-SIGMASK-LIMIT-FAIL] entrega senal 64");
    msg("[T006-SIGMASK-LIMIT-PASS] entrega64_no_implementada=1 sigtimedwait64_rechazado=1\n");
    return 0;
}

__attribute__((noreturn, used)) void c_start(u64 *sp) {
    const char *arg = sp[0] > 1 ? (const char *)sp[2] : "all";
    int result = 0;
    if (same(arg, "size")) result = test_sizes();
    else if (same(arg, "mask")) result = test_masks();
    else if (same(arg, "pending")) result = test_pending();
    else if (same(arg, "timed")) result = test_timed();
    else if (same(arg, "interact")) result = test_interaction();
    else if (same(arg, "mask64")) result = test_mask64();
    else if (same(arg, "badsig")) result = test_bad_signal();
    else if (same(arg, "portix64")) result = test_portix64();
    else if (same(arg, "all")) {
        if (!(result = test_sizes()) && !(result = test_masks()) &&
            !(result = test_pending()) && !(result = test_timed()) &&
            !(result = test_interaction()) && !(result = test_mask64()) &&
            !(result = test_bad_signal()))
            msg("[T006-SIGMASK-PASS] size=1 mask=1 pending=1 timed=1 pselect=1 mask64=1 badsig=1\n");
    } else { msg("[T006-SIGMASK-FAIL] argumento desconocido\n"); result = 64; }
    done(result);
}
__asm__(".global _start\n"
        "_start:\n"
        "mov %rsp,%rdi\n"
        "andq $-16,%rsp\n"
        "call c_start\n"
        "ud2\n");
