/* Un fork real de glibc debe restaurar exactamente la máscara del padre y del
 * hijo, incluso cuando la biblioteca bloquea todas las señales temporalmente.
 * La comprobación consulta la ABI Linux cruda, sin depende de sigset_t de libc. */
#define _GNU_SOURCE
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static long mask_op(int how, const uint64_t *set, uint64_t *old) {
    return syscall(SYS_rt_sigprocmask, how, set, old, sizeof(uint64_t));
}
int main(void) {
    uint64_t saved = 0;
    if (mask_op(2, NULL, &saved)) return 49;
    for (int with64 = 0; with64 < 2; with64++) {
        const uint64_t wanted = (1ULL << 9) | (1ULL << 11) | (with64 ? 1ULL << 63 : 0);
        uint64_t before = 0, after = 0;
        if (mask_op(2, &wanted, NULL) || mask_op(2, NULL, &before) || before != wanted) {
            dprintf(2, "[T006-FORKMASK-FAIL] preparar before=%016llx errno=%d\n",
                    (unsigned long long)before, errno); return 50;
        }
        pid_t child = fork();
        if (child < 0) { dprintf(2, "[T006-FORKMASK-FAIL] fork errno=%d\n", errno); return 51; }
        if (child == 0) {
            if (mask_op(2, NULL, &after) || after != wanted) {
                dprintf(2, "[T006-FORKMASK-CHILD-FAIL] after=%016llx expected=%016llx errno=%d\n",
                        (unsigned long long)after, (unsigned long long)wanted, errno);
                _exit(52);
            }
            _exit(0);
        }
        long query = mask_op(2, NULL, &after);
        int st = -1; pid_t waited = waitpid(child, &st, 0);
        if (query || after != wanted || waited != child || !WIFEXITED(st) || WEXITSTATUS(st)) {
            dprintf(2, "[T006-FORKMASK-FAIL] after=%016llx expected=%016llx query=%ld waited=%d child=%d status=%d errno=%d\n",
                    (unsigned long long)after, (unsigned long long)wanted, query,
                    (int)waited, (int)child, st, errno); return 53;
        }
    }
    if (mask_op(2, &saved, NULL)) { dprintf(2, "[T006-FORKMASK-FAIL] restaurar\n"); return 54; }
    puts("[T006-FORKMASK-PASS] glibc_fork=1 mascara_padre=1 mascara_hijo=1 mask64=1 status=0");
    return 0;
}
