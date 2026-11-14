#define _GNU_SOURCE
#include <stdio.h>
#include <errno.h>
#include <string.h>
#include <sys/socket.h>
#include <poll.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

static int enviar(int fd, void *buf, size_t n) {
    struct iovec iov = { .iov_base = buf, .iov_len = n };
    struct msghdr msg;
    memset(&msg, 0, sizeof(msg));
    msg.msg_iov = &iov;
    msg.msg_iovlen = 1;
    int r = sendmsg(fd, &msg, 0);
    dprintf(2, "[T006-UNIX-TX] fd=%d requested=%zu rc=%d\n", fd, n, r);
    return r == (int)n ? 0 : 1;
}
static int recibir(int fd, void *buf, size_t n, const char *quien) {
    struct pollfd pfd = { .fd = fd, .events = POLLIN, .revents = 0 };
    int pr = poll(&pfd, 1, 2000);
    dprintf(2, "[T006-UNIX-POLL] quien=%s fd=%d rc=%d revents=%d\n", quien, fd, pr, pfd.revents);
    if (pr != 1 || !(pfd.revents & POLLIN)) return -100;
    struct iovec iov = { .iov_base = buf, .iov_len = n };
    char control[64];
    memset(control, 0, sizeof(control));
    struct msghdr msg;
    memset(&msg, 0, sizeof(msg));
    msg.msg_iov = &iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control;
    msg.msg_controllen = sizeof(control);
    int r = recvmsg(fd, &msg, MSG_CMSG_CLOEXEC);
    dprintf(2, "[T006-UNIX-RX] quien=%s fd=%d capacity=%zu rc=%d controllen=%zu flags=%d\n",
            quien, fd, n, r, msg.msg_controllen, msg.msg_flags);
    if (r < 0) return r;

    /* libwayland vuelve a leer con MSG_DONTWAIT antes de despachar lo que ya
       recibio: sin datos nuevos debe obtener EAGAIN, nunca quedar bloqueado. */
    unsigned char extra;
    struct iovec iov2 = { .iov_base = &extra, .iov_len = 1 };
    struct msghdr msg2;
    memset(&msg2, 0, sizeof(msg2));
    msg2.msg_iov = &iov2;
    msg2.msg_iovlen = 1;
    errno = 0;
    int dr = recvmsg(fd, &msg2, MSG_DONTWAIT);
    dprintf(2, "[T006-UNIX-DONTWAIT] quien=%s fd=%d rc=%d errno=%d\n",
            quien, fd, dr, errno);
    if (dr != -1 || (errno != EAGAIN && errno != EWOULDBLOCK)) return -101;
    return r;
}
int main(void) {
    int sv[2];
    unsigned char a[24], b[124], in[512];
    for (unsigned i = 0; i < sizeof(a); i++) a[i] = (unsigned char)(i + 1);
    for (unsigned i = 0; i < sizeof(b); i++) b[i] = (unsigned char)(i * 3 + 1);
    alarm(10);
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv)) return 1;
    pid_t pid = fork();
    if (pid < 0) return 1;
    if (pid == 0) {
        if (enviar(sv[1], a, sizeof(a))) _exit(2);
        memset(in, 0, sizeof(in));
        int n = recibir(sv[1], in, sizeof(in), "hijo");
        if (n != (int)sizeof(b) || memcmp(in, b, sizeof(b))) _exit(3);
        _exit(0);
    }
    memset(in, 0, sizeof(in));
    int n = recibir(sv[0], in, sizeof(in), "padre");
    if (n != (int)sizeof(a) || memcmp(in, a, sizeof(a))) return 4;
    if (enviar(sv[0], b, sizeof(b))) return 5;
    int st = 0;
    if (waitpid(pid, &st, 0) != pid || !WIFEXITED(st) || WEXITSTATUS(st)) {
        dprintf(2, "[T006-UNIX-FAIL] child_status=%d\n", st);
        return 6;
    }
    puts("[T006-UNIX-PASS] request=24 response=124 bidireccional=1 dontwait=1");
    return 0;
}
