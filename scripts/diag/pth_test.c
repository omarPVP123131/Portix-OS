/* [HITO2] Reproducción mínima de sincronización POSIX dentro del invitado.
 *
 * Cada caso escribe su propio marcador y `pth_run.sh` lo ejecuta bajo
 * `busybox timeout 20`, de modo que un cuelgue no arrastra a los demás casos.
 * Objetivo: separar "el núcleo rompe hilos/futex" de "la secuencia concreta
 * de CMake rompe el núcleo".
 *
 * Uso: pth_test 1..6
 */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <string.h>
#include <signal.h>
#include <sys/wait.h>
#include <errno.h>

static void marca(const char *s) { write(1, s, strlen(s)); write(1, "\n", 1); }

/* 1: pthread_create + pthread_join de un hilo que sólo devuelve 7. */
static void *hilo_simple(void *arg) { (void)arg; marca("[PT] hilo corre"); return (void *)7L; }

/* 2: mutex compartido entre dos hilos. */
static pthread_mutex_t mtx = PTHREAD_MUTEX_INITIALIZER;
static void *hilo_mutex(void *arg) {
    (void)arg;
    pthread_mutex_lock(&mtx);
    marca("[PT] hilo tomo mutex");
    pthread_mutex_unlock(&mtx);
    return NULL;
}

/* 3 y 6: condición con señal desde otro hilo (productor/consumidor). */
static pthread_mutex_t cmtx = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t cnd = PTHREAD_COND_INITIALIZER;
static int listo = 0;
static void *hilo_senal(void *arg) {
    (void)arg;
    pthread_mutex_lock(&cmtx);
    listo = 1;
    pthread_cond_signal(&cnd);
    pthread_mutex_unlock(&cmtx);
    marca("[PT] hilo senalo");
    return NULL;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc < 2) { marca("uso: pth_test 1..6"); return 2; }
    int caso = atoi(argv[1]);
    if (caso == 1) {
        pthread_t t; void *ret = NULL;
        marca("[PT] caso 1: create+join");
        if (pthread_create(&t, NULL, hilo_simple, NULL) != 0) { marca("[PT] create FALLO"); return 1; }
        if (pthread_join(t, &ret) != 0) { marca("[PT] join FALLO"); return 1; }
        printf("[PT] join devolvio %ld\n", (long)ret);
        marca("[PT] caso 1 OK");
    } else if (caso == 2) {
        pthread_t t;
        marca("[PT] caso 2: mutex entre hilos");
        if (pthread_create(&t, NULL, hilo_mutex, NULL) != 0) { marca("[PT] create FALLO"); return 1; }
        if (pthread_join(t, NULL) != 0) { marca("[PT] join FALLO"); return 1; }
        marca("[PT] caso 2 OK");
    } else if (caso == 3) {
        pthread_t t;
        marca("[PT] caso 3: condvar signal/wait");
        if (pthread_create(&t, NULL, hilo_senal, NULL) != 0) { marca("[PT] create FALLO"); return 1; }
        pthread_mutex_lock(&cmtx);
        while (!listo) pthread_cond_wait(&cnd, &cmtx);
        pthread_mutex_unlock(&cmtx);
        if (pthread_join(t, NULL) != 0) { marca("[PT] join FALLO"); return 1; }
        marca("[PT] caso 3 OK");
    } else if (caso == 4) {
        marca("[PT] caso 4: fork+waitpid");
        pid_t p = fork();
        if (p == 0) { _exit(0); }
        if (p < 0) { marca("[PT] fork FALLO"); return 1; }
        int st = 0;
        if (waitpid(p, &st, 0) != p) { marca("[PT] waitpid FALLO"); return 1; }
        printf("[PT] hijo %d rc=%d\n", (int)p, WEXITSTATUS(st));
        marca("[PT] caso 4 OK");
    } else if (caso == 5) {
        marca("[PT] caso 5: fork+waitpid con SIGCHLD por defecto");
        struct sigaction sa;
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
    } else if (caso == 6) {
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
    } else {
        marca("[PT] caso desconocido");
        return 2;
    }
    return 0;
}
