/* [HITO2] Reproducción mínima de sincronización POSIX dentro del invitado.
 *
 * Se compila ESTÁTICO en el anfitrión (no hace falta el SDK dentro del
 * invitado) y se ejecuta directamente desde la consola del núcleo:
 *
 *     run /tmp/pth_test all
 *
 * `all` lanza cada caso en un proceso hijo con `alarm(20)`: si un caso se cuelga
 * en el núcleo, el hijo muere por SIGALRM (o no muere y el padre lo reporta) sin
 * arrastrar a los demás. Cada caso imprime líneas `[PT]` que el runner captura.
 *
 * Casos:
 *   1 create+join          2 mutex entre hilos     3 condvar signal/wait
 *   4 fork+waitpid         5 fork+waitpid SIGCHLD  6 dos rondas de condvar (CMake)
 */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <string.h>
#include <signal.h>
#include <sys/wait.h>
#include <errno.h>

static void marca(const char *s) {
    if (write(1, s, strlen(s)) < 0 || write(1, "\n", 1) < 0) { /* stdout cerrado: no hay a quién avisar */ }
}

/* ── recursos compartidos de los casos 3 y 6 ── */
static pthread_mutex_t cmtx = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t cnd = PTHREAD_COND_INITIALIZER;
static int listo = 0;
static pthread_mutex_t mtx = PTHREAD_MUTEX_INITIALIZER;

static void *hilo_simple(void *arg) { (void)arg; marca("[PT] hilo corre"); return (void *)7L; }

static void *hilo_mutex(void *arg) {
    (void)arg;
    pthread_mutex_lock(&mtx);
    marca("[PT] hilo tomo mutex");
    pthread_mutex_unlock(&mtx);
    return NULL;
}

static void *hilo_senal(void *arg) {
    (void)arg;
    pthread_mutex_lock(&cmtx);
    listo = 1;
    pthread_cond_signal(&cnd);
    pthread_mutex_unlock(&cmtx);
    marca("[PT] hilo senalo");
    return NULL;
}

static int caso1(void) {
    pthread_t t; void *ret = NULL;
    marca("[PT] caso 1: create+join");
    if (pthread_create(&t, NULL, hilo_simple, NULL) != 0) { marca("[PT] create FALLO"); return 1; }
    if (pthread_join(t, &ret) != 0) { marca("[PT] join FALLO"); return 1; }
    printf("[PT] join devolvio %ld\n", (long)ret);
    marca("[PT] caso 1 OK");
    return 0;
}

static int caso2(void) {
    pthread_t t;
    marca("[PT] caso 2: mutex entre hilos");
    if (pthread_create(&t, NULL, hilo_mutex, NULL) != 0) { marca("[PT] create FALLO"); return 1; }
    if (pthread_join(t, NULL) != 0) { marca("[PT] join FALLO"); return 1; }
    marca("[PT] caso 2 OK");
    return 0;
}

static int caso3(void) {
    pthread_t t;
    marca("[PT] caso 3: condvar signal/wait");
    listo = 0;
    if (pthread_create(&t, NULL, hilo_senal, NULL) != 0) { marca("[PT] create FALLO"); return 1; }
    pthread_mutex_lock(&cmtx);
    while (!listo) pthread_cond_wait(&cnd, &cmtx);
    pthread_mutex_unlock(&cmtx);
    if (pthread_join(t, NULL) != 0) { marca("[PT] join FALLO"); return 1; }
    marca("[PT] caso 3 OK");
    return 0;
}

static int caso4(void) {
    marca("[PT] caso 4: fork+waitpid");
    pid_t p = fork();
    if (p == 0) { _exit(0); }
    if (p < 0) { marca("[PT] fork FALLO"); return 1; }
    int st = 0;
    if (waitpid(p, &st, 0) != p) { marca("[PT] waitpid FALLO"); return 1; }
    printf("[PT] hijo %d rc=%d\n", (int)p, WEXITSTATUS(st));
    marca("[PT] caso 4 OK");
    return 0;
}

static int caso5(void) {
    struct sigaction sa;
    marca("[PT] caso 5: fork+waitpid con SIGCHLD por defecto");
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = SIG_DFL;
    sa.sa_flags = 0;
    sigaction(SIGCHLD, &sa, NULL);
    pid_t p = fork();
    if (p == 0) { _exit(3); }
    int st = 0;
    pid_t r = waitpid(p, &st, 0);
    if (r != p) { printf("[PT] waitpid devolvio %d errno=%d\n", (int)r, errno); return 1; }
    printf("[PT] hijo rc=%d\n", WEXITSTATUS(st));
    marca("[PT] caso 5 OK");
    return 0;
}

static int caso6(void) {
    marca("[PT] caso 6: dos rondas de condvar (patron CMake)");
    for (int r = 0; r < 2; r++) {
        pthread_t t;
        listo = 0;
        if (pthread_create(&t, NULL, hilo_senal, NULL) != 0) { marca("[PT] create FALLO"); return 1; }
        pthread_mutex_lock(&cmtx);
        while (!listo) pthread_cond_wait(&cnd, &cmtx);
        pthread_mutex_unlock(&cmtx);
        if (pthread_join(t, NULL) != 0) { marca("[PT] join FALLO"); return 1; }
    }
    marca("[PT] caso 6 OK");
    return 0;
}

static int ejecutar(int caso) {
    switch (caso) {
        case 1: return caso1();
        case 2: return caso2();
        case 3: return caso3();
        case 4: return caso4();
        case 5: return caso5();
        case 6: return caso6();
        default: marca("[PT] caso desconocido"); return 2;
    }
}

/* Un caso en un hijo con alarma: el cuelgue queda contenido. */
static void caso_aislado(int caso) {
    pid_t p = fork();
    if (p == 0) {
        alarm(20);
        _exit(ejecutar(caso));
    }
    if (p < 0) { marca("[PT] no se pudo aislar el caso"); return; }
    int st = 0;
    pid_t r = waitpid(p, &st, 0);
    if (r != p) {
        printf("[PT] caso %d: waitpid fallo errno=%d\n", caso, errno);
        marca("[PT] caso FALLO");
        return;
    }
    if (WIFSIGNALED(st)) {
        printf("[PT] caso %d: muerto por senal %d%s\n", caso, WTERMSIG(st),
               WTERMSIG(st) == SIGALRM ? " (CUELGUE: 20 s sin terminar)" : "");
        marca("[PT] caso CUELGA");
    } else {
        printf("[PT] caso %d: exit=%d%s\n", caso, WEXITSTATUS(st),
               WEXITSTATUS(st) == 0 ? " OK" : " FALLO");
    }
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc < 2) { marca("uso: pth_test <1..6|all>"); return 2; }
    if (strcmp(argv[1], "all") == 0) {
        marca("[PT] banco completo: 6 casos, 20 s cada uno");
        for (int c = 1; c <= 6; c++) caso_aislado(c);
        marca("[PT] banco terminado");
        return 0;
    }
    return ejecutar(atoi(argv[1]));
}
