/* T-006: prueba dinámica glibc de sigaction + restorer real, no ABI nativa.
 * Cobertura dirigida: handler simple, máscara, SIG_IGN y fork. */
#define _POSIX_C_SOURCE 200809L
#include <signal.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>
#include <errno.h>
#include <string.h>

static volatile sig_atomic_t received;
static volatile sig_atomic_t in_handler_mask;
static void handler(int sig) {
    sigset_t mask;
    received = sig;
    if (sigprocmask(SIG_SETMASK, NULL, &mask) == 0 &&
        sigismember(&mask, SIGUSR1) == 1 && sigismember(&mask, SIGUSR2) == 1)
        in_handler_mask = 1;
}
static void say(const char *s) { if (write(1, s, strlen(s)) < 0) { /* stdout cerrado: no hay a quién avisar */ } }
#define CHECK(c,code,marker) do { if (!(c)) { say(marker "\n"); return code; } } while (0)

int main(void) {
    struct sigaction action, query, old_usr1, old_usr2;
    sigset_t empty, oldmask, after;
    memset(&action, 0, sizeof(action));
    sigemptyset(&empty);
    CHECK(sigprocmask(SIG_SETMASK, &empty, &oldmask) == 0,
          51, "[T006-SIGACTION-GLIBC-FAIL] mascara inicial");
    action.sa_handler = handler;
    sigemptyset(&action.sa_mask);
    sigaddset(&action.sa_mask, SIGUSR2);
    CHECK(sigaction(SIGUSR1, &action, &old_usr1) == 0 &&
          sigaction(SIGUSR1, NULL, &query) == 0 && query.sa_handler == handler &&
          sigismember(&query.sa_mask, SIGUSR2) == 1,
          52, "[T006-SIGACTION-GLIBC-FAIL] instalar/consultar");
    CHECK(kill(getpid(), SIGUSR1) == 0 && received == SIGUSR1 && in_handler_mask == 1,
          53, "[T006-SIGACTION-GLIBC-FAIL] handler/restorer");
    CHECK(sigprocmask(SIG_SETMASK, NULL, &after) == 0 &&
          sigismember(&after, SIGUSR1) == 0 && sigismember(&after, SIGUSR2) == 0,
          54, "[T006-SIGACTION-GLIBC-FAIL] restaurar mascara");
    received = 0; in_handler_mask = 0;
    pid_t pid = fork();
    CHECK(pid >= 0, 55, "[T006-SIGACTION-GLIBC-FAIL] fork");
    if (pid == 0) {
        struct sigaction inherited;
        if (sigaction(SIGUSR1, NULL, &inherited) != 0 || inherited.sa_handler != handler ||
            sigismember(&inherited.sa_mask, SIGUSR2) != 1 || kill(getpid(), SIGUSR1) != 0 ||
            received != SIGUSR1 || in_handler_mask != 1) _exit(91);
        _exit(0);
    }
    int status = -1;
    pid_t got;
    do { got = waitpid(pid, &status, 0); } while (got < 0 && errno == EINTR);
    CHECK(got == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0 && received == 0,
          56, "[T006-SIGACTION-GLIBC-FAIL] hijo/restorer");
    memset(&action, 0, sizeof(action));
    action.sa_handler = SIG_IGN;
    sigemptyset(&action.sa_mask);
    CHECK(sigaction(SIGUSR2, &action, &old_usr2) == 0 && kill(getpid(), SIGUSR2) == 0,
          57, "[T006-SIGACTION-GLIBC-FAIL] ignorada");
    CHECK(sigaction(SIGUSR1, &old_usr1, NULL) == 0 &&
          sigaction(SIGUSR2, &old_usr2, NULL) == 0 &&
          sigprocmask(SIG_SETMASK, &oldmask, NULL) == 0,
          58, "[T006-SIGACTION-GLIBC-FAIL] restaurar disposicion");
    say("[T006-SIGACTION-GLIBC-PASS] glibc=1 handler=1 restorer=1 mask=1 fork=1 ignore=1\n");
    return 0;
}
