#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

#define PAGINA 4096u
#define DOS_PAGINAS 8192u

static int fallo(const char *etapa, size_t pos, unsigned got, unsigned expected) {
    dprintf(2, "[T006-SHM-FAIL] etapa=%s pos=%zu got=%u expected=%u errno=%d\n",
            etapa, pos, got, expected, errno);
    return 1;
}

static void llenar(unsigned char *p, size_t n, unsigned mul, unsigned sum) {
    for (size_t i = 0; i < n; i++) p[i] = (unsigned char)((i * mul + sum) & 0xffu);
}

static int comprobar(const unsigned char *p, size_t n, unsigned mul, unsigned sum,
                     const char *etapa) {
    for (size_t i = 0; i < n; i++) {
        unsigned expected = (i * mul + sum) & 0xffu;
        if (p[i] != expected) return fallo(etapa, i, p[i], expected);
    }
    return 0;
}

static int poner(int fd, char c) { return write(fd, &c, 1) == 1 ? 0 : -1; }
static int tomar(int fd, char *c) {
    ssize_t n = read(fd, c, 1);
    int error = errno;
    if (n != 1) {
        dprintf(2, "[T006-SHM-READ] fd=%d retorno=%zd errno=%d\n", fd, n, error);
        errno = error;
        return -1;
    }
    return 0;
}

/* Los dos mappings se crean DESPUÉS del fork: no pueden compartir por herencia. */
static int independiente(void) {
    int fd = memfd_create("t006-independiente", 0);
    int sv[2] = {-1, -1};
    if (fd < 0 || posix_fallocate(fd, 0, DOS_PAGINAS) != 0
        || socketpair(AF_UNIX, SOCK_STREAM, 0, sv))
        return fallo("independiente-fallocate", 0, 0, 1);
    pid_t pid = fork();
    if (pid < 0) return fallo("independiente-fork", 0, 0, 1);
    if (pid == 0) {
        close(sv[0]);
        unsigned char *p = mmap(NULL, DOS_PAGINAS, PROT_READ | PROT_WRITE,
                                MAP_SHARED, fd, 0);
        if (p == MAP_FAILED) { poner(sv[1], 'E'); _exit(20); }
        llenar(p, DOS_PAGINAS, 37, 11);
        if (poner(sv[1], 'C')) _exit(21);
        char c = 0;
        if (tomar(sv[1], &c) || c != 'P') _exit(22);
        /* El padre escribió la segunda página sin msync ni munmap. */
        if (comprobar(p + PAGINA, PAGINA, 53, 7, "hijo-ve-padre")) _exit(23);
        if (munmap(p, DOS_PAGINAS)) _exit(24);
        _exit(0);
    }
    close(sv[1]);
    char c = 0;
    if (tomar(sv[0], &c) || c != 'C') return fallo("independiente-sincronizacion", 0, c, 'C');
    unsigned char *p = mmap(NULL, DOS_PAGINAS, PROT_READ | PROT_WRITE,
                            MAP_SHARED, fd, 0);
    if (p == MAP_FAILED) return fallo("independiente-mmap-padre", 0, 0, 1);
    /* Primera lectura del padre: antes de cualquier msync/munmap del hijo. */
    if (comprobar(p, DOS_PAGINAS, 37, 11, "padre-ve-hijo")) return 1;
    llenar(p + PAGINA, PAGINA, 53, 7);
    if (poner(sv[0], 'P')) return fallo("independiente-respuesta", 0, 0, 1);
    int st = 0;
    if (waitpid(pid, &st, 0) != pid || !WIFEXITED(st) || WEXITSTATUS(st) != 0)
        return fallo("independiente-hijo", 0, (unsigned)st, 0);

    /* El hijo ya desmapeó: el mapping del padre debe seguir vivo. */
    if (comprobar(p + PAGINA, PAGINA, 53, 7, "padre-tras-munmap-hijo")) return 1;
    if (munmap(p, DOS_PAGINAS)) return fallo("independiente-munmap-padre", 0, 0, 1);
    for (unsigned vuelta = 0; vuelta < 16; vuelta++) {
        p = mmap(NULL, DOS_PAGINAS, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (p == MAP_FAILED) return fallo("independiente-remap", vuelta, 0, 1);
        if (comprobar(p + PAGINA, PAGINA, 53, 7, "persistencia-remap")) return 1;
        if (munmap(p, DOS_PAGINAS)) return fallo("independiente-remunmap", vuelta, 0, 1);
    }
    close(sv[0]);
    close(fd);
    return 0;
}

/* Un mapping ya presente al hacer fork debe seguir siendo MAP_SHARED. */
static int heredado(void) {
    int fd = memfd_create("t006-heredado", 0);
    int sv[2] = {-1, -1};
    if (fd < 0 || ftruncate(fd, PAGINA) || socketpair(AF_UNIX, SOCK_STREAM, 0, sv))
        return fallo("heredado-preparacion", 0, 0, 1);
    unsigned char *p = mmap(NULL, PAGINA, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (p == MAP_FAILED) return fallo("heredado-mmap-inicial", 0, 0, 1);
    llenar(p, PAGINA, 19, 3);
    pid_t pid = fork();
    if (pid < 0) return fallo("heredado-fork", 0, 0, 1);
    if (pid == 0) {
        close(sv[0]);
        if (comprobar(p, PAGINA, 19, 3, "hijo-inicial")) _exit(30);
        llenar(p, PAGINA, 29, 5);
        if (poner(sv[1], 'H')) _exit(31);
        char c = 0;
        if (tomar(sv[1], &c) || c != 'Q') _exit(32);
        if (comprobar(p, PAGINA, 61, 13, "hijo-ve-padre-heredado")) _exit(33);
        if (munmap(p, PAGINA)) _exit(34);
        _exit(0);
    }
    close(sv[1]);
    char c = 0;
    if (tomar(sv[0], &c) || c != 'H') return fallo("heredado-sincronizacion", 0, c, 'H');
    if (comprobar(p, PAGINA, 29, 5, "padre-ve-hijo-heredado")) return 1;
    llenar(p, PAGINA, 61, 13);
    if (poner(sv[0], 'Q')) return fallo("heredado-respuesta", 0, 0, 1);
    int st = 0;
    if (waitpid(pid, &st, 0) != pid || !WIFEXITED(st) || WEXITSTATUS(st) != 0)
        return fallo("heredado-hijo", 0, (unsigned)st, 0);
    if (comprobar(p, PAGINA, 61, 13, "padre-tras-salir-hijo")) return 1;
    if (munmap(p, PAGINA)) return fallo("heredado-munmap-padre", 0, 0, 1);
    p = mmap(NULL, PAGINA, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (p == MAP_FAILED) return fallo("heredado-remap", 0, 0, 1);
    int rc = comprobar(p, PAGINA, 61, 13, "heredado-persistencia");
    if (munmap(p, PAGINA) && !rc) rc = fallo("heredado-remunmap", 0, 0, 1);
    close(sv[0]);
    close(fd);
    return rc;
}

int main(void) {
    if (independiente()) return 1;
    if (heredado()) return 1;
    puts("[T006-SHM-PASS] independiente=8192 heredado=4096 remaps=16 sin_msync=1 fallocate=8192");
    return 0;
}
