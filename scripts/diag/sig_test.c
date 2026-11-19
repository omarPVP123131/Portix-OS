/* [HITO2] Verificación dirigida del arreglo de entrega de señales.
 *
 * El fallo: al entregar una señal, el núcleo exigía que el RSP guardado en el
 * marco estuviera por encima de la zona roja; cuando la interrupción llegaba
 * con la aplicación escribiendo bajo RSP, devolvía EFAULT y el proceso moría
 * con la señal por defecto (`code=145` = 128 + SIGCHLD). Aquí se fuerza esa
 * ventana con un `alloca` grande dentro del manejador de SIGCHLD, que es
 * justo lo que hace glibc en `pthread_join` y en `sigaction`.
 *
 * Se compila estático en el anfitrión y se sirve por HTTP:
 *     run /tmp/sig_test
 *
 * Salida: líneas `[SIGT]`; termina con `[SIGT] TODO OK` o `[SIGT] FALLO`.
 */
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <errno.h>

static volatile int chld = 0;

/* Manejador que se queda pegado al borde de la pila: 8 KiB de `alloca` antes de
 * tocar nada deja el RSP muy cerca del límite de la página. */
static void al_sigchld(int sig) {
    (void)sig;
    char *bajo = (char *)__builtin_alloca(8192);
    memset(bajo, 0xA5, 8192);
    chld++;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int fallos = 0;

    /* 1. sigaction(SIGCHLD) con manejador: no debe dar EFAULT. */
    struct sigaction sa;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = al_sigchld;
    sa.sa_flags = SA_RESTART;
    sigemptyset(&sa.sa_mask);
    errno = 0;
    if (sigaction(SIGCHLD, &sa, NULL) != 0) {
        printf("[SIGT] sigaction(SIGCHLD) fallo errno=%d\n", errno);
        fallos++;
    } else {
        printf("[SIGT] sigaction(SIGCHLD) ok\n");
    }

    /* 2. Ocho hijos seguidos: cada SIGCHLD debe entregarse al manejador. */
    const char *marca = "marca";
    int esperados = 0;
    for (int i = 0; i < 8; i++) {
        pid_t p = fork();
        if (p == 0) {
            size_t n = strlen(marca);
            if (write(1, marca, n) != (ssize_t)n) _exit(9);
            _exit(0);
        }
        if (p < 0) { printf("[SIGT] fork fallo errno=%d\n", errno); fallos++; break; }
        int st = 0;
        pid_t r = waitpid(p, &st, 0);
        if (r != p) { printf("[SIGT] waitpid fallo errno=%d\n", errno); fallos++; }
        else esperados++;
        usleep(20000);
    }
    printf("[SIGT] hijos recogidos=%d manejador=%d\n", esperados, chld);
    if (chld == 0) { printf("[SIGT] el manejador no se ejecuto nunca\n"); fallos++; }

    /* 3. Senal con manejador propio desde fuera (SIGUSR1): misma ruta. */
    struct sigaction su;
    memset(&su, 0, sizeof su);
    su.sa_handler = al_sigchld;
    sigemptyset(&su.sa_mask);
    if (sigaction(SIGUSR1, &su, NULL) != 0) {
        printf("[SIGT] sigaction(SIGUSR1) fallo errno=%d\n", errno);
        fallos++;
    }
    int antes = chld;
    kill(getpid(), SIGUSR1);
    usleep(50000);
    printf("[SIGT] SIGUSR1 entregada=%d\n", chld > antes);
    if (chld <= antes) fallos++;

    /* 4. SIGCHLD por defecto (SIG_DFL): no debe matar al padre. */
    struct sigaction dfl;
    memset(&dfl, 0, sizeof dfl);
    dfl.sa_handler = SIG_DFL;
    sigemptyset(&dfl.sa_mask);
    sigaction(SIGCHLD, &dfl, NULL);
    pid_t p = fork();
    if (p == 0) _exit(7);
    int st = 0;
    if (waitpid(p, &st, 0) != p || WEXITSTATUS(st) != 7) {
        printf("[SIGT] SIG_DFL: waitpid inesperado st=%d\n", st);
        fallos++;
    } else {
        printf("[SIGT] SIG_DFL ok rc=%d\n", WEXITSTATUS(st));
    }

    printf(fallos == 0 ? "[SIGT] TODO OK\n" : "[SIGT] FALLO\n");
    return fallos == 0 ? 0 : 1;
}
