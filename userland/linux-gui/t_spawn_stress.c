/*
 * t_spawn_stress.c — ejercicio de cierre del síntoma «posix_spawn: Bad address»
 * (familia TLB rancio; T-092 en docs/plan/TICKETS.md).
 *
 * Bajo carga multi-CPU, lanza procesos con posix_spawn de glibc en bucle desde
 * varios hilos y comprueba que ninguna llamada devuelve EFAULT (el síntoma:
 * lectura de usuario con traducción vieja). Un fallo imprime
 * «T-SPAWN-FAILURE errno=...» y sale con rc=1.
 *
 * Compilar ESTÁTICO en el anfitrión y ejecutar dentro del invitado:
 *   gcc -O2 -static -pthread t_spawn_stress.c -o t_spawn_stress
 * Uso: ./t_spawn_stress [hilos] [spawns_por_hilo]   (2 250 por defecto)
 */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <sched.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

static int threads = 2, spawns = 250;
static volatile int failures = 0, done = 0;

static void *worker(void *arg) {
    long cpu = (long)arg;
    cpu_set_t set;
    CPU_ZERO(&set);
    CPU_SET((int)(cpu % 2), &set);
    pthread_setaffinity_np(pthread_self(), sizeof(set), &set);

    char *argv[] = { "/bin/busybox", "true", NULL };
    for (int i = 0; i < spawns; i++) {
        pid_t pid = 0;
        int rc = posix_spawn(&pid, "/bin/busybox", NULL, NULL, argv, environ);
        if (rc != 0) {
            fprintf(stderr, "T-SPAWN-FAILURE errno=%d (%s) hilo=%ld i=%d\n",
                    rc, strerror(rc), cpu, i);
            __sync_fetch_and_add(&failures, 1);
            continue;
        }
        int st = 0;
        waitpid(pid, &st, 0);
        __sync_fetch_and_add(&done, 1);
    }
    return NULL;
}

int main(int argc, char **argv) {
    if (argc > 1) threads = atoi(argv[1]);
    if (argc > 2) spawns = atoi(argv[2]);
    printf("T-SPAWN-START hilos=%d spawns/hilo=%d\n", threads, spawns);
    fflush(stdout);

    pthread_t th[16];
    if (threads > 16) threads = 16;
    for (long t = 0; t < threads; t++)
        pthread_create(&th[t], NULL, worker, (void *)t);
    for (int t = 0; t < threads; t++)
        pthread_join(th[t], NULL);

    printf("T-SPAWN-END hechos=%d fallos=%d %s\n", done, failures,
           failures == 0 ? "ALL-OK" : "FALLOS");
    return failures == 0 ? 0 : 1;
}
