/*
 * px-bench: linea base de rendimiento de Portix frente a Debian y Alpine.
 *
 * El MISMO binario estatico (x86_64, ABI de Linux) corre en los tres sistemas,
 * en la misma VM de QEMU (scripts/baseline.py). Cada medida repite su
 * operacion durante `ms` milisegundos, `reps` veces, y da la mediana, el minimo
 * y el maximo del coste por operacion. Nada depende de ficheros del sistema:
 * los ficheros de prueba se crean en el directorio de trabajo.
 *
 * Uso: px-bench <directory_de_work> [ms_by_repeat=300] [repeticiones=5]
 * Salida (una linea por medida, entre BENCH-START y BENCH-END):
 *   BENCH <name> median=<v> min=<v> max=<v> unit=<ns|us|MB/s> ops=<n>
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define VERSION 2
#define MAX_REPS 15

static const char *work_dir;
static char self_path[4096];
static long ms_rep = 300;
static int reps = 5;

static uint64_t now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000ull + (uint64_t)t.tv_nsec;
}

static void die(const char *what) {
    printf("BENCH-ERROR %s errno=%d\n", what, errno);
    fflush(stdout);
    _exit(3);
}

static int cmp_d(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return x < y ? -1 : x > y;
}

static void report(const char *name, double *v, int n, const char *unit, uint64_t ops) {
    qsort(v, n, sizeof(double), cmp_d);
    double median = (n % 2) ? v[n / 2] : (v[n / 2 - 1] + v[n / 2]) / 2.0;
    printf("BENCH %s median=%.1f min=%.1f max=%.1f unit=%s ops=%" PRIu64 "\n",
           name, median, v[0], v[n - 1], unit, ops);
    fflush(stdout);
}

/* Paso real del reloj: el menor salto no nulo entre dos lecturas seguidas de
 * CLOCK_MONOTONIC (50 muestras). `clock_getres` es lo que el sistema declara;
 * esto es lo que se ve. -1 si el reloj no avanza en un segundo. */
static int64_t clock_step(void) {
    int64_t smallest = -1;
    for (int i = 0; i < 50; i++) {
        uint64_t t0 = now_ns(), t1, limit = t0 + 1000000000ull;
        int spins = 0;
        do {
            t1 = now_ns();
            /* sin lectura del reloj de pared: si el monotonico no avanza en
               millones de vueltas, se da por parado */
            if (++spins > 50000000) return -1;
        } while (t1 == t0 && t1 < limit);
        if (t1 == t0) return -1;
        int64_t d = (int64_t)(t1 - t0);
        if (smallest < 0 || d < smallest) smallest = d;
    }
    return smallest;
}

/* Repite `op` en tandas hasta pasar `ms_rep`; devuelve ns por operacion. */
typedef void (*op_t)(void);
static uint64_t ops_total;
static double measure_batch(op_t op, int batch) {
    uint64_t deadline = ms_rep * 1000000ull, n = 0, t0 = now_ns(), dt;
    do {
        for (int i = 0; i < batch; i++) op();
        n += batch;
        dt = now_ns() - t0;
    } while (dt < deadline);
    ops_total += n;
    return (double)dt / (double)n;
}

static void measure(const char *name, op_t op, int batch, int en_us) {
    double v[MAX_REPS];
    ops_total = 0;
    op(); /* calentamiento */
    for (int r = 0; r < reps; r++) {
        v[r] = measure_batch(op, batch);
        if (en_us) v[r] /= 1000.0;
    }
    report(name, v, reps, en_us ? "us" : "ns", ops_total);
}

/* ---- operaciones ---- */
static char fixed_file[4200];
static char tmp_file[4200];

static void op_syscall(void) { syscall(SYS_getppid); }
/* CPUID (hoja 0) desde Ring 3: con KVM es siempre una salida a la VM. glibc
 * ejecuta decenas en cada arranque de un proceso (tamaños de caché); medirlo en
 * los tres sistemas separa el coste de la salida del de cada núcleo. */
static void op_cpuid(void) {
    unsigned a = 0, b, c = 0, d;
    __asm__ volatile("cpuid" : "+a"(a), "=b"(b), "+c"(c), "=d"(d));
}

static void op_open_close(void) {
    int fd = open(fixed_file, O_RDONLY);
    if (fd < 0) die("open");
    close(fd);
}

static void op_stat(void) {
    struct stat st;
    if (stat(fixed_file, &st) != 0) die("stat");
}

static int zero_fd = -1;
static char buf4k[4096];
static void op_read_zero(void) {
    if (read(zero_fd, buf4k, sizeof buf4k) != (ssize_t)sizeof buf4k) die("read /dev/zero");
}

static void op_create_delete(void) {
    int fd = open(tmp_file, O_CREAT | O_WRONLY | O_TRUNC, 0644);
    if (fd < 0) die("creat");
    close(fd);
    if (unlink(tmp_file) != 0) die("unlink");
}

static void op_fork(void) {
    pid_t p = fork();
    if (p < 0) die("fork");
    if (p == 0) _exit(0);
    int st;
    if (waitpid(p, &st, 0) != p) die("waitpid");
}

static void op_fork_exec(void) {
    pid_t p = fork();
    if (p < 0) die("fork");
    if (p == 0) {
        char *argv[] = { self_path, "--noop", NULL };
        char *envp[] = { NULL };
        execve(self_path, argv, envp);
        /* [T-220] El errno del hijo: el padre sólo ve el 127. */
        char m[64];
        int n = snprintf(m, sizeof m, "BENCH-ERROR execve-hijo errno=%d\n", errno);
        if (n > 0 && write(1, m, (size_t)n) < 0) _exit(126);
        _exit(127);
    }
    int st;
    if (waitpid(p, &st, 0) != p) die("waitpid");
    if (!WIFEXITED(st) || WEXITSTATUS(st) != 0) { errno = WIFEXITED(st) ? WEXITSTATUS(st) : -1; die("execve"); }
}

static void *thread_noop(void *a) { return a; }
static void op_thread(void) {
    pthread_t t;
    if (pthread_create(&t, NULL, thread_noop, NULL) != 0) die("pthread_create");
    pthread_join(t, NULL);
}

/* [T-287] Desglose de pthread_create + pthread_join: cuánto tarda la creación,
 * cuánto tarda el hijo en arrancar (se pone la hora él mismo, su primera
 * instrucción en Ring 3) y cuánto el join. Una espera de 5 ms o más es un
 * tick del PIT (100 Hz): son las esperas que no se resuelven hasta la
 * siguiente interrupción del temporizador. La hora del hijo va en variables
 * atómicas porque el hijo puede correr en otra CPU; también apunta en qué CPU
 * arrancó (`sched_getcpu`), para ver si el hijo reclamó el AP. */
static pthread_t g_stamp_thread;
static _Atomic int64_t g_child_first_ns;
static _Atomic int64_t g_child_end_ns;
static _Atomic int g_child_cpu;

static void *thread_stamp(void *a) {
    atomic_store(&g_child_first_ns, (int64_t)now_ns());
    atomic_store(&g_child_cpu, sched_getcpu());
    /* Última instrucción de la función del hilo: lo que pase después (glibc
     * saliendo, la syscall de exit y el despertar del núcleo) no ve el hijo. */
    atomic_store(&g_child_end_ns, (int64_t)now_ns());
    (void)a;
    return a;
}

/* [T-287] Lee `futex_wakes:` de /proc/smp: el camino del despertar visto por
 * el núcleo (flipped/running/kernel_loop/exit_pick_null/wakes/blocks). */
static void read_futex_wakes(uint64_t out[21]) {
    for (int i = 0; i < 21; i++) out[i] = 0;
    FILE *f = fopen("/proc/smp", "r");
    if (!f) return;
    char line[512];
    while (fgets(line, sizeof line, f)) {
        if (sscanf(line, "futex_wakes: flipped %" PRIu64 " running %" PRIu64 " kernel_loop %" PRIu64 " exit_pick_null %" PRIu64 " wakes %" PRIu64 " blocks %" PRIu64 " pick_pid %" PRIu64 " skip_pid %" PRIu64 " skip_why %" PRIu64 " skip_n %" PRIu64 " flip_pid %" PRIu64 " parks %" PRIu64 " bell_try %" PRIu64 " bsp_only %" PRIu64 " bell_sent %" PRIu64 " f2_recv %" PRIu64 " f2_bsp %" PRIu64 " f2_r3 %" PRIu64 " f2_idle %" PRIu64 " f2_tick %" PRIu64 " handoff %" PRIu64,
                   &out[0], &out[1], &out[2], &out[3], &out[4], &out[5],
                   &out[6], &out[7], &out[8], &out[9], &out[10], &out[11],
                   &out[12], &out[13], &out[14], &out[15], &out[16], &out[17],
                   &out[18], &out[19], &out[20]) == 21) break;
    }
    fclose(f);
}

static void measure_thread_breakdown(int n) {
    enum { NMAX = 300 };
    static double v_create[NMAX], v_child[NMAX], v_end[NMAX], v_join[NMAX];
    int ticked_create = 0, ticked_child = 0, ticked_join = 0, child_never = 0;
    int c0 = 0, c1 = 0, cx = 0;
    uint64_t kw0[21], kw1[21];
    read_futex_wakes(kw0);
    for (int i = 0; i < n; i++) {
        pthread_t t;
        atomic_store(&g_child_first_ns, 0);
        atomic_store(&g_child_end_ns, 0);
        uint64_t t0 = now_ns();
        if (pthread_create(&t, NULL, thread_stamp, NULL) != 0) die("pthread_create");
        uint64_t t1 = now_ns();
        if (pthread_join(t, NULL) != 0) die("pthread_join");
        uint64_t t2 = now_ns();
        v_create[i] = (double)(t1 - t0) / 1000.0;
        v_join[i] = (double)(t2 - t1) / 1000.0;
        int64_t cs = atomic_load(&g_child_first_ns);
        if (cs == 0) { child_never++; v_child[i] = -1.0; }
        else v_child[i] = (double)(cs - (int64_t)t0) / 1000.0;
        int64_t ce = atomic_load(&g_child_end_ns);
        v_end[i] = ce ? (double)(ce - (int64_t)t0) / 1000.0 : -1.0;
        int cc = atomic_load(&g_child_cpu);
        if (cc == 0) c0++; else if (cc == 1) c1++; else cx++;
        if (t1 - t0 >= 5000000ull) ticked_create++;
        if (cs && cs - (int64_t)t0 >= 5000000) ticked_child++;
        if (t2 - t1 >= 5000000ull) ticked_join++;
    }
    read_futex_wakes(kw1);
    qsort(v_create, n, sizeof(double), cmp_d);
    qsort(v_child, n, sizeof(double), cmp_d);
    qsort(v_end, n, sizeof(double), cmp_d);
    qsort(v_join, n, sizeof(double), cmp_d);
    printf("[THREAD] n=%d unit=us join_p50=%.1f join_max=%.1f "
           "k_flips=%" PRIu64 " k_running=%" PRIu64 " k_kloop=%" PRIu64 " k_exit_null=%" PRIu64 " k_wakes=%" PRIu64 " "
           "k_pick_pid=%" PRIu64 " k_flip_pid=%" PRIu64 " k_skip_pid=%" PRIu64 " k_skip_why=%" PRIu64 " k_skip_n=%" PRIu64 " k_parks=%" PRIu64 " "
           "k_bell=%" PRIu64 " k_bsponly=%" PRIu64 " k_sent=%" PRIu64 " k_f2recv=%" PRIu64 " k_f2bsp=%" PRIu64 " k_f2r3=%" PRIu64 " k_f2idle=%" PRIu64 " k_f2tick=%" PRIu64 " k_handoff=%" PRIu64 " "
           "create_p50=%.1f create_max=%.1f child_p50=%.1f child_end_p50=%.1f "
           "create_ticked=%d child_ticked=%d join_ticked=%d child_never=%d "
           "child_cpu0=%d child_cpu1=%d child_cpuX=%d\n",
           n, v_join[n / 2], v_join[n - 1],
           kw1[0] - kw0[0], kw1[1] - kw0[1], kw1[2] - kw0[2],
           kw1[3] - kw0[3], kw1[4] - kw0[4],
           kw1[6], kw1[10], kw1[7], kw1[8],
           kw1[9], kw1[11] - kw0[11],
           kw1[12] - kw0[12], kw1[13] - kw0[13], kw1[14] - kw0[14],
           kw1[15] - kw0[15], kw1[16] - kw0[16], kw1[17] - kw0[17],
           kw1[18] - kw0[18], kw1[19] - kw0[19], kw1[20] - kw0[20],
           v_create[n / 2], v_create[n - 1],
           v_child[n / 2], v_end[n / 2],
           ticked_create, ticked_child, ticked_join, child_never,
           c0, c1, cx);
    fflush(stdout);
    (void)g_stamp_thread;
}

/* Tuberia ida y vuelta: 1 byte al hijo y 1 de vuelta. */
static int to_child[2], from_child[2];
static void op_pipe(void) {
    char c = 'x';
    if (write(to_child[1], &c, 1) != 1) die("write pipe");
    if (read(from_child[0], &c, 1) != 1) die("read pipe");
}

static void measure_pipe(void) {
    if (pipe(to_child) || pipe(from_child)) die("pipe");
    pid_t p = fork();
    if (p < 0) die("fork");
    if (p == 0) {
        char c;
        close(to_child[1]); close(from_child[0]);
        while (read(to_child[0], &c, 1) == 1) if (write(from_child[1], &c, 1) != 1) break;
        _exit(0);
    }
    close(to_child[0]); close(from_child[1]);
    measure("pipe_ida_lap", op_pipe, 64, 0);
    close(to_child[1]);
    int st; waitpid(p, &st, 0);
    close(from_child[0]);
}

/* Fallos de pagina: 16 MiB anonimos tocados pagina a pagina (ns por pagina). */
static void measure_faults(void) {
    const size_t size = 16u << 20, page = 4096;
    double v[MAX_REPS];
    uint64_t ops = 0;
    for (int r = 0; r < reps; r++) {
        uint64_t n = 0, t_total = 0, deadline = ms_rep * 1000000ull;
        while (t_total < deadline) {
            volatile char *m = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
            if (m == MAP_FAILED) die("mmap");
            uint64_t t0 = now_ns();
            for (size_t o = 0; o < size; o += page) m[o] = 1;
            t_total += now_ns() - t0;
            n += size / page;
            munmap((void *)m, size);
        }
        v[r] = (double)t_total / (double)n;
        ops += n;
    }
    report("page_failure", v, reps, "ns", ops);
}

/* E/S de fichero: escribir 16 MiB en bloques de 64 KiB + fsync, y releerlos,
 * cada cosa repetida hasta llenar la ventana de `ms_rep` (como las demas: con
 * un reloj de 10 ms una sola pasada de 70 ms tendria un 14 % de error). */
static void measure_file(void) {
    const size_t block = 64u << 10, total = 16u << 20;
    static char b[64u << 10];
    memset(b, 0xa5, sizeof b);
    double vw[MAX_REPS], vr[MAX_REPS];
    uint64_t pw = 0, pr = 0, deadline = ms_rep * 1000000ull;
    for (int r = 0; r < reps; r++) {
        uint64_t n = 0, t0 = now_ns(), dt;
        do {
            int fd = open(tmp_file, O_CREAT | O_WRONLY | O_TRUNC, 0644);
            if (fd < 0) die("open escribir");
            for (size_t h = 0; h < total; h += block) if (write(fd, b, block) != (ssize_t)block) die("write");
            if (fsync(fd) != 0) die("fsync");
            close(fd);
            n++;
            dt = now_ns() - t0;
        } while (dt < deadline);
        vw[r] = (double)n * total / (1 << 20) / ((double)dt / 1e9);
        pw += n;
        n = 0;
        t0 = now_ns();
        do {
            int fd = open(tmp_file, O_RDONLY);
            if (fd < 0) die("open leer");
            size_t bytes_read = 0;
            ssize_t k;
            while ((k = read(fd, b, block)) > 0) bytes_read += (size_t)k;
            close(fd);
            if (bytes_read != total) { errno = 0; die("relectura corta"); }
            n++;
            dt = now_ns() - t0;
        } while (dt < deadline);
        vr[r] = (double)n * total / (1 << 20) / ((double)dt / 1e9);
        pr += n;
    }
    unlink(tmp_file);
    report("write_file_fsync", vw, reps, "MB/s", pw * (total / block));
    report("reread_file", vr, reps, "MB/s", pr * (total / block));
}

int main(int argc, char **argv) {
    if (argc >= 2 && strcmp(argv[1], "--noop") == 0) return 0;
    if (argc < 2) {
        fprintf(stderr, "uso: %s <directory_de_work> [ms_by_repeat] [repeticiones]\n", argv[0]);
        return 2;
    }
    work_dir = argv[1];
    if (argc >= 3) ms_rep = atol(argv[2]);
    if (argc >= 4) reps = atoi(argv[3]);
    if (ms_rep < 10) ms_rep = 10;
    if (reps < 1) reps = 1;
    if (reps > MAX_REPS) reps = MAX_REPS;
    ssize_t k = readlink("/proc/self/exe", self_path, sizeof self_path - 1);
    if (k > 0 && self_path[0] == '/') self_path[k] = 0;
    else if (argv[0][0] == '/') snprintf(self_path, sizeof self_path, "%s", argv[0]);
    else { errno = ENOENT; die("ruta absoluta del binario"); }
    snprintf(fixed_file, sizeof fixed_file, "%s/px-bench.fixed", work_dir);
    snprintf(tmp_file, sizeof tmp_file, "%s/px-bench.tmp", work_dir);
    int fd = open(fixed_file, O_CREAT | O_WRONLY | O_TRUNC, 0644);
    if (fd < 0) die("crear fichero fijo");
    if (write(fd, "px-bench\n", 9) != 9) die("write fijo");
    close(fd);
    zero_fd = open("/dev/zero", O_RDONLY);
    if (zero_fd < 0) die("open /dev/zero");

    struct timespec res = {0, 0};
    clock_getres(CLOCK_MONOTONIC, &res);
    printf("BENCH-START version=%d ms=%ld reps=%d\n", VERSION, ms_rep, reps);
    printf("BENCH-INFO clock_res_ns=%" PRId64 " clock_step_ns=%" PRId64 " cpus=%ld\n",
           (int64_t)res.tv_sec * 1000000000 + res.tv_nsec, clock_step(), sysconf(_SC_NPROCESSORS_ONLN));
    fflush(stdout);
    measure("syscall_getppid", op_syscall, 256, 0);
    measure("cpuid", op_cpuid, 64, 0);
    measure("open_close", op_open_close, 32, 0);
    measure("stat", op_stat, 32, 0);
    measure("read_dev_zero_4k", op_read_zero, 32, 0);
    measure("create_delete", op_create_delete, 8, 1);
    measure_pipe();
    measure("fork_wait", op_fork, 1, 1);
    measure("fork_exec_wait", op_fork_exec, 1, 1);
    measure("thread_create_join", op_thread, 4, 1);
    /* [T-287] Sólo con el filtro --thread: el desglose por fases del hilo.
     * Sin el filtro la tabla queda igual (mismas filas que siempre). */
    if (argc >= 5 && strcmp(argv[4], "--thread") == 0) {
        int n = 300;
        if (argc >= 6) { n = atoi(argv[5]); if (n < 1) n = 1; if (n > 300) n = 300; }
        measure_thread_breakdown(n);
        unlink(fixed_file);
        printf("BENCH-END\n");
        fflush(stdout);
        return 0;
    }
    measure_faults();
    measure_file();
    unlink(fixed_file);
    printf("BENCH-END\n");
    fflush(stdout);
    return 0;
}
