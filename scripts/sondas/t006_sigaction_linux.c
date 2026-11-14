/* T-006: syscall Linux x86-64 rt_sigaction, con el mismo ELF en Linux y
 * Portix. No usa ABI nativa ni libc. Casos aislados para A/B; no certifica
 * SA_SIGINFO/ucontext, SA_RESTART, todas las señales ni señales concurrentes. */
typedef unsigned long u64;
typedef unsigned int u32;
struct ka { u64 handler, flags, restorer, mask; };
#define SA_RESTORER 0x04000000UL
#define USR1 (1UL << 9)
#define USR2 (1UL << 11)
#define KILL (1UL << 8)
#define STOP (1UL << 18)
#define HIGH64 (1UL << 63)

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
    sc6(60, code, 0, 0, 0, 0, 0); for (;;) {}
}
static int same(const char *a, const char *b) {
    while (*a && *a == *b) { a++; b++; } return *a == *b;
}
#define CHECK(c,code,marker) do { if (!(c)) { msg(marker "\n"); return code; } } while (0)

__attribute__((used, visibility("hidden"))) volatile int restorer_seen;
static volatile int handler_seen;
static volatile u64 handler_mask;

/* El kernel Linux ignora RDI en rt_sigreturn; el valor no nulo también hace
 * evidente un dispatcher que lo interprete como puntero de frame nativo. */
__attribute__((naked, noinline, used)) static void restorer(void) {
    __asm__ volatile("incl restorer_seen(%rip)\n"
                     "mov $0x1234,%rdi\n"
                     "mov $15,%rax\n"
                     "syscall\n"
                     "ud2\n");
}
static void handler(int sig) {
    u64 current = 0;
    handler_seen = sig;
    if (sc6(14, 2, 0, (long)&current, 8, 0, 0) == 0) handler_mask = current;
}
static long act(int sig, const struct ka *newact, struct ka *old, u64 size) {
    return sc6(13, sig, (long)newact, (long)old, size, 0, 0);
}

static int test_size(void) {
    struct { struct ka a; u64 sentinel; } guarded = {{0,0,0,0}, 0x123456789abcdef0UL};
    struct ka ignore = {1,0,0,0};
    CHECK(act(10, 0, &guarded.a, 7) == -22 && act(10, 0, &guarded.a, 16) == -22,
          41, "[T006-SIGACTION-SIZE-FAIL] sigsetsize");
    CHECK(act(10, (const struct ka *)1, 0, 8) == -14 &&
          act(10, 0, (struct ka *)1, 8) == -14,
          41, "[T006-SIGACTION-SIZE-FAIL] efault");
    CHECK(act(9, 0, &guarded.a, 8) == 0 && guarded.a.handler == 0 &&
          guarded.sentinel == 0x123456789abcdef0UL && act(9, &ignore, 0, 8) == -22 &&
          act(19, 0, &guarded.a, 8) == 0 && act(19, &ignore, 0, 8) == -22,
          41, "[T006-SIGACTION-SIZE-FAIL] consulta kill/stop");
    msg("[T006-SIGACTION-SIZE-PASS] size=1 efault=1 consulta=1 limites=1\n");
    return 0;
}

static int test_layout(void) {
    struct ka requested = {1, SA_RESTORER, (u64)restorer, USR2 | HIGH64 | KILL | STOP};
    struct ka prior = {~0UL,~0UL,~0UL,~0UL}, got = {~0UL,~0UL,~0UL,~0UL};
    CHECK(act(10, &requested, &prior, 8) == 0 && prior.handler == 0,
          42, "[T006-SIGACTION-LAYOUT-FAIL] instalar");
    CHECK(act(10, 0, &got, 8) == 0 && got.handler == 1 &&
          got.flags == SA_RESTORER && got.restorer == (u64)restorer &&
          got.mask == (USR2 | HIGH64),
          42, "[T006-SIGACTION-LAYOUT-FAIL] handler/flags/restorer/mask");
    /* act y oldact pueden apuntar a la misma estructura. */
    struct ka alias = {0,0,0,0};
    CHECK(act(10, &alias, &alias, 8) == 0 && alias.handler == 1 &&
          alias.flags == SA_RESTORER && alias.restorer == (u64)restorer &&
          alias.mask == (USR2 | HIGH64),
          42, "[T006-SIGACTION-LAYOUT-FAIL] alias");
    got.handler = ~0UL;
    CHECK(act(10, 0, &got, 8) == 0 && got.handler == 0,
          42, "[T006-SIGACTION-LAYOUT-FAIL] reemplazo");
    msg("[T006-SIGACTION-LAYOUT-PASS] handler=1 flags=1 restorer=1 mask=1 mask64=1 alias=1\n");
    return 0;
}

static int install_handler(void) {
    struct ka a = {(u64)handler, SA_RESTORER, (u64)restorer, USR2 | HIGH64};
    return (int)act(10, &a, 0, 8);
}
static int do_handler_test(void) {
    u64 old = ~0UL, after = ~0UL, zero = 0;
    CHECK(sc6(14, 2, (long)&zero, (long)&old, 8, 0, 0) == 0,
          43, "[T006-SIGACTION-HANDLER-FAIL] mascara inicial");
    CHECK(install_handler() == 0, 43, "[T006-SIGACTION-HANDLER-FAIL] instalar");
    long self = sc6(39,0,0,0,0,0,0);
    CHECK(self > 0 && sc6(62,self,10,0,0,0,0) == 0,
          43, "[T006-SIGACTION-HANDLER-FAIL] kill");
    CHECK(handler_seen == 10 && restorer_seen == 1,
          43, "[T006-SIGACTION-HANDLER-FAIL] handler/restorer");
    CHECK((handler_mask & (USR1 | USR2 | HIGH64)) == (USR1 | USR2 | HIGH64),
          43, "[T006-SIGACTION-HANDLER-FAIL] mascara en handler");
    CHECK(sc6(14, 2, 0, (long)&after, 8, 0, 0) == 0 && after == 0 &&
          sc6(14, 2, (long)&old, 0, 8, 0, 0) == 0,
          43, "[T006-SIGACTION-HANDLER-FAIL] restauracion");
    msg("[T006-SIGACTION-HANDLER-PASS] handler=1 restorer=1 rdi_no_cero=1 mask=1 restore=1\n");
    return 0;
}

static int test_fork(void) {
    handler_seen = 0; restorer_seen = 0; handler_mask = 0;
    CHECK(install_handler() == 0, 44, "[T006-SIGACTION-FORK-FAIL] instalar");
    long child = sc6(57,0,0,0,0,0,0);
    CHECK(child >= 0, 44, "[T006-SIGACTION-FORK-FAIL] fork");
    if (child == 0) {
        struct ka got = {0,0,0,0};
        if (act(10,0,&got,8) != 0 || got.handler != (u64)handler ||
            got.flags != SA_RESTORER || got.restorer != (u64)restorer ||
            got.mask != (USR2 | HIGH64)) done(90);
        long self = sc6(39,0,0,0,0,0,0);
        if (self <= 0 || sc6(62,self,10,0,0,0,0) != 0 || handler_seen != 10 || restorer_seen != 1) done(91);
        done(0);
    }
    int status = -1;
    long waited;
    do { waited = sc6(61,child,(long)&status,0,0,0,0); } while (waited == -4);
    CHECK(waited == child && status == 0 && handler_seen == 0 && restorer_seen == 0,
          44, "[T006-SIGACTION-FORK-FAIL] hijo/restorer");
    msg("[T006-SIGACTION-FORK-PASS] heredado=1 restorer=1 child_status=0\n");
    return 0;
}

__attribute__((noreturn, used)) void c_start(u64 *sp) {
    const char *arg = sp[0] > 1 ? (const char *)sp[2] : "all";
    int result = 0;
    if (same(arg, "size")) result = test_size();
    else if (same(arg, "layout")) result = test_layout();
    else if (same(arg, "handler")) result = do_handler_test();
    else if (same(arg, "fork")) result = test_fork();
    else if (same(arg, "all")) {
        if (!(result = test_size()) && !(result = test_layout()) &&
            !(result = do_handler_test()) && !(result = test_fork()))
            msg("[T006-SIGACTION-PASS] size=1 layout=1 handler=1 fork=1\n");
    } else { msg("[T006-SIGACTION-FAIL] argumento desconocido\n"); result = 64; }
    done(result);
}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
