/*
 * px-banco: linea base de rendimiento de Portix frente a Debian y Alpine.
 *
 * El MISMO binario estatico (x86_64, ABI de Linux) corre en los tres sistemas,
 * en la misma VM de QEMU (scripts/linea_base.py). Cada medida repite su
 * operacion durante `ms` milisegundos, `reps` veces, y da la mediana, el minimo
 * y el maximo del coste por operacion. Nada depende de ficheros del sistema:
 * los ficheros de prueba se crean en el directorio de trabajo.
 *
 * Uso: px-banco <directorio_de_trabajo> [ms_por_repeticion=300] [repeticiones=5]
 * Salida (una linea por medida, entre BANCO-INICIO y BANCO-FIN):
 *   BANCO <nombre> mediana=<v> min=<v> max=<v> unidad=<ns|us|MB/s> ops=<n>
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <pthread.h>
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

static const char *dir_trabajo;
static char yo[4096];
static long ms_rep = 300;
static int reps = 5;

static uint64_t ahora_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000ull + (uint64_t)t.tv_nsec;
}

static void morir(const char *que) {
    printf("BANCO-ERROR %s errno=%d\n", que, errno);
    fflush(stdout);
    _exit(3);
}

static int cmp_d(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return x < y ? -1 : x > y;
}

static void informar(const char *nombre, double *v, int n, const char *unidad, uint64_t ops) {
    qsort(v, n, sizeof(double), cmp_d);
    double med = (n % 2) ? v[n / 2] : (v[n / 2 - 1] + v[n / 2]) / 2.0;
    printf("BANCO %s mediana=%.1f min=%.1f max=%.1f unidad=%s ops=%" PRIu64 "\n",
           nombre, med, v[0], v[n - 1], unidad, ops);
    fflush(stdout);
}

/* Paso real del reloj: el menor salto no nulo entre dos lecturas seguidas de
 * CLOCK_MONOTONIC (50 muestras). `clock_getres` es lo que el sistema declara;
 * esto es lo que se ve. -1 si el reloj no avanza en un segundo. */
static int64_t paso_del_reloj(void) {
    int64_t menor = -1;
    for (int i = 0; i < 50; i++) {
        uint64_t t0 = ahora_ns(), t1, limite = t0 + 1000000000ull;
        int vueltas = 0;
        do {
            t1 = ahora_ns();
            /* sin lectura del reloj de pared: si el monotonico no avanza en
               millones de vueltas, se da por parado */
            if (++vueltas > 50000000) return -1;
        } while (t1 == t0 && t1 < limite);
        if (t1 == t0) return -1;
        int64_t d = (int64_t)(t1 - t0);
        if (menor < 0 || d < menor) menor = d;
    }
    return menor;
}

/* Repite `op` en tandas hasta pasar `ms_rep`; devuelve ns por operacion. */
typedef void (*op_t)(void);
static uint64_t ops_total;
static double medir_tanda(op_t op, int tanda) {
    uint64_t fin = ms_rep * 1000000ull, n = 0, t0 = ahora_ns(), dt;
    do {
        for (int i = 0; i < tanda; i++) op();
        n += tanda;
        dt = ahora_ns() - t0;
    } while (dt < fin);
    ops_total += n;
    return (double)dt / (double)n;
}

static void medir(const char *nombre, op_t op, int tanda, int en_us) {
    double v[MAX_REPS];
    ops_total = 0;
    op(); /* calentamiento */
    for (int r = 0; r < reps; r++) {
        v[r] = medir_tanda(op, tanda);
        if (en_us) v[r] /= 1000.0;
    }
    informar(nombre, v, reps, en_us ? "us" : "ns", ops_total);
}

/* ---- operaciones ---- */
static char f_fijo[4200];
static char f_tmp[4200];

static void op_syscall(void) { syscall(SYS_getppid); }
/* CPUID (hoja 0) desde Ring 3: con KVM es siempre una salida a la VM. glibc
 * ejecuta decenas en cada arranque de un proceso (tamaños de caché); medirlo en
 * los tres sistemas separa el coste de la salida del de cada núcleo. */
static void op_cpuid(void) {
    unsigned a = 0, b, c = 0, d;
    __asm__ volatile("cpuid" : "+a"(a), "=b"(b), "+c"(c), "=d"(d));
}

static void op_abrir_cerrar(void) {
    int fd = open(f_fijo, O_RDONLY);
    if (fd < 0) morir("open");
    close(fd);
}

static void op_stat(void) {
    struct stat st;
    if (stat(f_fijo, &st) != 0) morir("stat");
}

static int fd_cero = -1;
static char buf4k[4096];
static void op_leer_cero(void) {
    if (read(fd_cero, buf4k, sizeof buf4k) != (ssize_t)sizeof buf4k) morir("read /dev/zero");
}

static void op_crear_borrar(void) {
    int fd = open(f_tmp, O_CREAT | O_WRONLY | O_TRUNC, 0644);
    if (fd < 0) morir("creat");
    close(fd);
    if (unlink(f_tmp) != 0) morir("unlink");
}

static void op_fork(void) {
    pid_t p = fork();
    if (p < 0) morir("fork");
    if (p == 0) _exit(0);
    int st;
    if (waitpid(p, &st, 0) != p) morir("waitpid");
}

static void op_fork_exec(void) {
    pid_t p = fork();
    if (p < 0) morir("fork");
    if (p == 0) {
        char *argv[] = { yo, "--nada", NULL };
        char *envp[] = { NULL };
        execve(yo, argv, envp);
        /* [T-220] El errno del hijo: el padre sólo ve el 127. */
        char m[64];
        int n = snprintf(m, sizeof m, "BANCO-ERROR execve-hijo errno=%d\n", errno);
        if (n > 0 && write(1, m, (size_t)n) < 0) _exit(126);
        _exit(127);
    }
    int st;
    if (waitpid(p, &st, 0) != p) morir("waitpid");
    if (!WIFEXITED(st) || WEXITSTATUS(st) != 0) { errno = WIFEXITED(st) ? WEXITSTATUS(st) : -1; morir("execve"); }
}

static void *hilo_nada(void *a) { return a; }
static void op_hilo(void) {
    pthread_t t;
    if (pthread_create(&t, NULL, hilo_nada, NULL) != 0) morir("pthread_create");
    pthread_join(t, NULL);
}

/* Tuberia ida y vuelta: 1 byte al hijo y 1 de vuelta. */
static int ida[2], vuelta[2];
static void op_tuberia(void) {
    char c = 'x';
    if (write(ida[1], &c, 1) != 1) morir("write pipe");
    if (read(vuelta[0], &c, 1) != 1) morir("read pipe");
}

static void medir_tuberia(void) {
    if (pipe(ida) || pipe(vuelta)) morir("pipe");
    pid_t p = fork();
    if (p < 0) morir("fork");
    if (p == 0) {
        char c;
        close(ida[1]); close(vuelta[0]);
        while (read(ida[0], &c, 1) == 1) if (write(vuelta[1], &c, 1) != 1) break;
        _exit(0);
    }
    close(ida[0]); close(vuelta[1]);
    medir("tuberia_ida_vuelta", op_tuberia, 64, 0);
    close(ida[1]);
    int st; waitpid(p, &st, 0);
    close(vuelta[0]);
}

/* Fallos de pagina: 16 MiB anonimos tocados pagina a pagina (ns por pagina). */
static void medir_fallos(void) {
    const size_t tam = 16u << 20, pag = 4096;
    double v[MAX_REPS];
    uint64_t ops = 0;
    for (int r = 0; r < reps; r++) {
        uint64_t n = 0, t_acum = 0, fin = ms_rep * 1000000ull;
        while (t_acum < fin) {
            volatile char *m = mmap(NULL, tam, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
            if (m == MAP_FAILED) morir("mmap");
            uint64_t t0 = ahora_ns();
            for (size_t o = 0; o < tam; o += pag) m[o] = 1;
            t_acum += ahora_ns() - t0;
            n += tam / pag;
            munmap((void *)m, tam);
        }
        v[r] = (double)t_acum / (double)n;
        ops += n;
    }
    informar("fallo_de_pagina", v, reps, "ns", ops);
}

/* E/S de fichero: escribir 16 MiB en bloques de 64 KiB + fsync, y releerlos,
 * cada cosa repetida hasta llenar la ventana de `ms_rep` (como las demas: con
 * un reloj de 10 ms una sola pasada de 70 ms tendria un 14 % de error). */
static void medir_fichero(void) {
    const size_t bloque = 64u << 10, total = 16u << 20;
    static char b[64u << 10];
    memset(b, 0xa5, sizeof b);
    double vw[MAX_REPS], vr[MAX_REPS];
    uint64_t pw = 0, pr = 0, fin = ms_rep * 1000000ull;
    for (int r = 0; r < reps; r++) {
        uint64_t n = 0, t0 = ahora_ns(), dt;
        do {
            int fd = open(f_tmp, O_CREAT | O_WRONLY | O_TRUNC, 0644);
            if (fd < 0) morir("open escribir");
            for (size_t h = 0; h < total; h += bloque) if (write(fd, b, bloque) != (ssize_t)bloque) morir("write");
            if (fsync(fd) != 0) morir("fsync");
            close(fd);
            n++;
            dt = ahora_ns() - t0;
        } while (dt < fin);
        vw[r] = (double)n * total / (1 << 20) / ((double)dt / 1e9);
        pw += n;
        n = 0;
        t0 = ahora_ns();
        do {
            int fd = open(f_tmp, O_RDONLY);
            if (fd < 0) morir("open leer");
            size_t leidos = 0;
            ssize_t k;
            while ((k = read(fd, b, bloque)) > 0) leidos += (size_t)k;
            close(fd);
            if (leidos != total) { errno = 0; morir("relectura corta"); }
            n++;
            dt = ahora_ns() - t0;
        } while (dt < fin);
        vr[r] = (double)n * total / (1 << 20) / ((double)dt / 1e9);
        pr += n;
    }
    unlink(f_tmp);
    informar("escribir_fichero_fsync", vw, reps, "MB/s", pw * (total / bloque));
    informar("releer_fichero", vr, reps, "MB/s", pr * (total / bloque));
}

int main(int argc, char **argv) {
    if (argc >= 2 && strcmp(argv[1], "--nada") == 0) return 0;
    if (argc < 2) {
        fprintf(stderr, "uso: %s <directorio_de_trabajo> [ms_por_repeticion] [repeticiones]\n", argv[0]);
        return 2;
    }
    dir_trabajo = argv[1];
    if (argc >= 3) ms_rep = atol(argv[2]);
    if (argc >= 4) reps = atoi(argv[3]);
    if (ms_rep < 10) ms_rep = 10;
    if (reps < 1) reps = 1;
    if (reps > MAX_REPS) reps = MAX_REPS;
    ssize_t k = readlink("/proc/self/exe", yo, sizeof yo - 1);
    if (k > 0 && yo[0] == '/') yo[k] = 0;
    else if (argv[0][0] == '/') snprintf(yo, sizeof yo, "%s", argv[0]);
    else { errno = ENOENT; morir("ruta absoluta del binario"); }
    snprintf(f_fijo, sizeof f_fijo, "%s/px-banco.fijo", dir_trabajo);
    snprintf(f_tmp, sizeof f_tmp, "%s/px-banco.tmp", dir_trabajo);
    int fd = open(f_fijo, O_CREAT | O_WRONLY | O_TRUNC, 0644);
    if (fd < 0) morir("crear fichero fijo");
    if (write(fd, "px-banco\n", 9) != 9) morir("write fijo");
    close(fd);
    fd_cero = open("/dev/zero", O_RDONLY);
    if (fd_cero < 0) morir("open /dev/zero");

    struct timespec res = {0, 0};
    clock_getres(CLOCK_MONOTONIC, &res);
    printf("BANCO-INICIO version=%d ms=%ld reps=%d\n", VERSION, ms_rep, reps);
    printf("BANCO-INFO reloj_res_ns=%" PRId64 " reloj_paso_ns=%" PRId64 " cpus=%ld\n",
           (int64_t)res.tv_sec * 1000000000 + res.tv_nsec, paso_del_reloj(), sysconf(_SC_NPROCESSORS_ONLN));
    fflush(stdout);
    medir("syscall_getppid", op_syscall, 256, 0);
    medir("cpuid", op_cpuid, 64, 0);
    medir("abrir_cerrar", op_abrir_cerrar, 32, 0);
    medir("stat", op_stat, 32, 0);
    medir("leer_dev_zero_4k", op_leer_cero, 32, 0);
    medir("crear_borrar", op_crear_borrar, 8, 1);
    medir_tuberia();
    medir("fork_wait", op_fork, 1, 1);
    medir("fork_exec_wait", op_fork_exec, 1, 1);
    medir("hilo_crear_unir", op_hilo, 4, 1);
    medir_fallos();
    medir_fichero();
    unlink(f_fijo);
    printf("BANCO-FIN\n");
    fflush(stdout);
    return 0;
}
