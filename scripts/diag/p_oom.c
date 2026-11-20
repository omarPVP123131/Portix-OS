/* p_oom.c — sonda de agotamiento de memoria (T-042).
 *
 * Reserva y TOCA 512 MiB anónimos sobre una máquina de ~428 MiB de RAM útil.
 * Comportamiento exigido: al agotarse los marcos, el núcleo debe matar al
 * proceso con SIGKILL y una traza [OOM] ("acceso valido sin marcos"), nunca
 * con SIGSEGV: un SIGSEGV sobre memoria válida hace que gcc reporte "internal
 * compiler error" y el diagnóstico miente.
 *
 * Salida esperada: trazas [OOM-P] de avance, traza [OOM] del núcleo y
 * PROC: exit ... code=9 (SIGKILL). Si la sonda sobrevive, devuelve 0 e
 * imprime [OOM-P] INESPERADO: el entorno no alcanzó el agotamiento.
 */
#define _GNU_SOURCE
#include <stdio.h>
#include <sys/mman.h>

int main(void) {
    const unsigned long TOTAL = 512UL * 1024UL * 1024UL;
    char *p = mmap((void *)0, TOTAL, PROT_READ | PROT_WRITE,
                   MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) {
        printf("[OOM-P] mmap fallo\n");
        return 3;
    }
    printf("[OOM-P] mmap %lu MiB reservado, tocando\n", TOTAL / (1024UL * 1024UL));
    unsigned long tocados = 0;
    for (unsigned long i = 0; i < TOTAL; i += 4096UL) {
        p[i] = (char)(i >> 12);
        tocados++;
        if ((tocados & 0x3FFFUL) == 0) {
            printf("[OOM-P] tocados %lu MiB\n", (i + 4096UL) / (1024UL * 1024UL));
        }
    }
    printf("[OOM-P] INESPERADO: sobrevivio a %lu MiB\n", TOTAL / (1024UL * 1024UL));
    return 0;
}
