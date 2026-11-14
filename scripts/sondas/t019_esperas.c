#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int fallos;

static int64_t ahora_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return -1;
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static int64_t transcurrido(int64_t inicio) {
    int64_t fin = ahora_ms();
    return inicio < 0 || fin < 0 ? -1 : fin - inicio;
}

static void comprobar(int condicion, const char *nombre) {
    if (!condicion) fallos++;
    printf("[T019-CHECK] %s=%s\n", nombre, condicion ? "ok" : "FALLO");
}

static void alarma_nop(int sig) {
    (void)sig;
}

static void prueba_pipe_15(void) {
    int fds[2];
    char byte = 0;
    if (pipe(fds) != 0) {
        printf("[T019-PIPE] pipe errno=%d\n", errno);
        comprobar(0, "pipe_creado");
        return;
    }
    pid_t hijo = fork();
    if (hijo < 0) {
        comprobar(0, "pipe_fork");
        close(fds[0]); close(fds[1]);
        return;
    }
    if (hijo == 0) {
        close(fds[0]);
        sleep(15);
        ssize_t n = write(fds[1], "P", 1);
        close(fds[1]);
        _exit(n == 1 ? 0 : 1);
    }
    close(fds[1]);
    int64_t inicio = ahora_ms();
    ssize_t n = read(fds[0], &byte, 1);
    int error = errno;
    int64_t ms = transcurrido(inicio);
    close(fds[0]);
    int estado = 0;
    waitpid(hijo, &estado, 0);
    printf("[T019-PIPE] read=%zd errno=%d ms=%lld data=%c child=%d\n",
           n, error, (long long)ms, byte ? byte : '-', estado);
    comprobar(n == 1 && byte == 'P' && ms >= 14000 && estado == 0,
              "pipe_espera_15s_sin_EOF_prematuro");
}

static void prueba_fifo_sigalrm(void) {
    char ruta[128];
    snprintf(ruta, sizeof(ruta), "/tmp/t019_signal_%ld", (long)getpid());
    unlink(ruta);
    if (mkfifo(ruta, 0600) != 0) {
        printf("[T019-FIFO-SIGNAL] mkfifo errno=%d\n", errno);
        comprobar(0, "fifo_signal_mkfifo");
        return;
    }
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = alarma_nop;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = 0;
    if (sigaction(SIGALRM, &sa, NULL) != 0) {
        comprobar(0, "fifo_signal_sigaction");
        unlink(ruta);
        return;
    }
    alarm(22);
    int64_t inicio = ahora_ms();
    errno = 0;
    int fd = open(ruta, O_RDONLY);
    int error = errno;
    int64_t ms = transcurrido(inicio);
    alarm(0);
    if (fd >= 0) close(fd);
    unlink(ruta);
    printf("[T019-FIFO-SIGNAL] open=%d errno=%d ms=%lld\n", fd, error, (long long)ms);
    comprobar(fd < 0 && error == EINTR && ms >= 20000,
              "fifo_open_bloqueado_22s_y_EINTR");
}

static void prueba_fifo_pareja(void) {
    char ruta[128];
    snprintf(ruta, sizeof(ruta), "/tmp/t019_pair_%ld", (long)getpid());
    unlink(ruta);
    if (mkfifo(ruta, 0600) != 0) {
        comprobar(0, "fifo_pair_mkfifo");
        return;
    }
    pid_t hijo = fork();
    if (hijo < 0) {
        comprobar(0, "fifo_pair_fork");
        unlink(ruta);
        return;
    }
    if (hijo == 0) {
        sleep(15);
        int fd = open(ruta, O_WRONLY);
        if (fd < 0) _exit(2);
        ssize_t n = write(fd, "F", 1);
        close(fd);
        _exit(n == 1 ? 0 : 3);
    }
    char byte = 0;
    int64_t inicio = ahora_ms();
    int fd = open(ruta, O_RDONLY);
    int error = errno;
    int64_t open_ms = transcurrido(inicio);
    ssize_t n = fd < 0 ? -1 : read(fd, &byte, 1);
    if (fd >= 0) close(fd);
    int estado = 0;
    waitpid(hijo, &estado, 0);
    unlink(ruta);
    printf("[T019-FIFO-PAIR] open=%d errno=%d open_ms=%lld read=%zd data=%c child=%d\n",
           fd, error, (long long)open_ms, n, byte ? byte : '-', estado);
    comprobar(fd >= 0 && open_ms >= 14000 && n == 1 && byte == 'F' && estado == 0,
              "fifo_open_espera_pareja_15s");
}

static void prueba_fifo_no_bloqueante(void) {
    char ruta[128];
    snprintf(ruta, sizeof(ruta), "/tmp/t019_nonblock_%ld", (long)getpid());
    unlink(ruta);
    if (mkfifo(ruta, 0600) != 0) {
        comprobar(0, "fifo_nonblock_mkfifo");
        return;
    }
    errno = 0;
    int escritor = open(ruta, O_WRONLY | O_NONBLOCK);
    int error_sin_lector = errno;
    if (escritor >= 0) close(escritor);
    printf("[T019-FIFO-NONBLOCK] escritor_sin_lector=%d errno=%d\n", escritor, error_sin_lector);
    comprobar(escritor < 0 && error_sin_lector == ENXIO, "fifo_nonblock_ENXIO");

    int lector = open(ruta, O_RDONLY | O_NONBLOCK);
    comprobar(lector >= 0, "fifo_nonblock_lector_inmediato");
    escritor = open(ruta, O_WRONLY | O_NONBLOCK);
    comprobar(escritor >= 0, "fifo_nonblock_pareja_inmediata");
    char byte = 0;
    ssize_t nw = escritor >= 0 ? write(escritor, "N", 1) : -1;
    ssize_t nr = lector >= 0 ? read(lector, &byte, 1) : -1;
    printf("[T019-FIFO-NONBLOCK] write=%zd read=%zd data=%c\n", nw, nr, byte ? byte : '-');
    comprobar(nw == 1 && nr == 1 && byte == 'N', "fifo_nonblock_datos");
    if (lector >= 0) close(lector);
    if (escritor >= 0) close(escritor);
    unlink(ruta);
}

int main(void) {
    setbuf(stdout, NULL);
    printf("[T019-INICIO] pid=%ld\n", (long)getpid());
    prueba_pipe_15();
    prueba_fifo_sigalrm();
    prueba_fifo_pareja();
    prueba_fifo_no_bloqueante();
    printf("[T019-FIN] fallos=%d\n", fallos);
    if (fallos == 0) {
        printf("[T019-PASS] esperas de pipe/FIFO sin EOF ni apertura prematura\n");
        return 0;
    }
    printf("[T019-FAIL] quedan %d comprobaciones fallidas\n", fallos);
    return 1;
}
