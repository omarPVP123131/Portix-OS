/* La interfaz pública glibc de sigsuspend, sin wrappers ni bibliotecas simuladas. */
#define _GNU_SOURCE
#include <errno.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static volatile sig_atomic_t seen, watchdog, mask_ok;
static void on_signal(int sig) {
    if (sig==SIGALRM) { watchdog=1; return; }
    sigset_t m;
    seen=sig;
    if (sigprocmask(SIG_SETMASK,NULL,&m)==0 && sigismember(&m,SIGUSR1)==1 &&
        (sigismember(&m,SIGUSR2)==1)==(mask_ok==2) &&
        sigismember(&m,SIGKILL)==0 && sigismember(&m,SIGSTOP)==0 &&
        (sigismember(&m,64)==1)==(mask_ok==2)) mask_ok+=10;
}
static int install(int sig) {
    struct sigaction a;
    memset(&a,0,sizeof(a)); a.sa_handler=on_signal; sigemptyset(&a.sa_mask);
    return sigaction(sig,&a,NULL);
}
#define CHECK(c,code,s) do { if (!(c)) { puts(s); return code; } } while(0)
static int pending(void) {
    sigset_t initial, saved, temp, after;
    sigemptyset(&initial); sigaddset(&initial,SIGUSR1); sigaddset(&initial,SIGUSR2); sigaddset(&initial,64);
    CHECK(sigprocmask(SIG_SETMASK,&initial,&saved)==0 && install(SIGUSR1)==0,
          51,"[T006-SIGSUSPEND-GLIBC-PENDING-FAIL] setup");
    seen=watchdog=0; mask_ok=2;
    CHECK(kill(getpid(),SIGUSR1)==0 && seen==0,51,"[T006-SIGSUSPEND-GLIBC-PENDING-FAIL] pending");
    sigemptyset(&temp); sigaddset(&temp,SIGUSR2); sigaddset(&temp,64);
    sigaddset(&temp,SIGKILL); sigaddset(&temp,SIGSTOP);
    errno=0; int ret=sigsuspend(&temp), err=errno;
    CHECK(ret==-1 && err==EINTR && seen==SIGUSR1,51,"[T006-SIGSUSPEND-GLIBC-PENDING-FAIL] EINTR");
    if (mask_ok!=12) { puts("[T006-SIGSUSPEND-GLIBC-PENDING-OLD] mascara temporal incorrecta"); return 51; }
    CHECK(sigprocmask(SIG_SETMASK,NULL,&after)==0 && sigismember(&after,SIGUSR1)==1 &&
          sigismember(&after,SIGUSR2)==1 && sigismember(&after,64)==1 &&
          sigprocmask(SIG_SETMASK,&saved,NULL)==0,51,"[T006-SIGSUSPEND-GLIBC-PENDING-FAIL] restore");
    puts("[T006-SIGSUSPEND-GLIBC-PENDING-PASS] errno=EINTR mask=1 shadow64=1 restore=1"); return 0;
}
static int wake(void) {
    sigset_t initial,saved,temp,after;
    cpu_set_t affinity,one; CPU_ZERO(&affinity); CPU_ZERO(&one);
    CHECK(sched_getaffinity(0,sizeof(affinity),&affinity)==0,52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] getaffinity");
    int cpu=-1; for (int i=0;i<CPU_SETSIZE;i++) if (CPU_ISSET(i,&affinity)) {cpu=i; break;}
    CHECK(cpu>=0,52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] sin CPU permitida");
    CPU_SET(cpu,&one);
    CHECK(sched_setaffinity(0,sizeof(one),&one)==0,52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] setaffinity");
    sigemptyset(&initial); sigaddset(&initial,SIGUSR1); sigemptyset(&temp);
    CHECK(sigprocmask(SIG_SETMASK,&initial,&saved)==0 && install(SIGUSR1)==0 && install(SIGALRM)==0,
          52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] setup");
    seen=watchdog=0; mask_ok=0;
    int sv[2]; CHECK(socketpair(AF_UNIX,SOCK_STREAM,0,sv)==0,52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] socketpair");
    pid_t parent=getpid(), child=fork();
    CHECK(child>=0,52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] fork");
    if (child==0) {
        close(sv[0]); char c=0;
        if (read(sv[1],&c,1)!=1 || c!='G') _exit(90);
        struct timespec delay={0,200000000};
        if (nanosleep(&delay,NULL)!=0 || kill(parent,SIGUSR1)!=0) _exit(91);
        if (read(sv[1],&c,1)!=1 || c!='A') _exit(92);
        _exit(0);
    }
    close(sv[1]); alarm(2); char c='G';
    CHECK(write(sv[0],&c,1)==1,52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] handshake");
    puts("[T006-SIGSUSPEND-GLIBC-WAKE-READY] hijo vivo"); fflush(stdout);
    errno=0; int ret=sigsuspend(&temp),err=errno; alarm(0);
    int was_watchdog=watchdog, was_seen=seen, was_mask=mask_ok;
    c='A'; ssize_t ack=write(sv[0],&c,1); int status=-1;
    pid_t waited; do {waited=waitpid(child,&status,0);} while(waited<0 && errno==EINTR);
    close(sv[0]);
    CHECK(ack==1 && waited==child && WIFEXITED(status) && WEXITSTATUS(status)==0,
          52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] hijo");
    CHECK(sigprocmask(SIG_SETMASK,NULL,&after)==0 && sigismember(&after,SIGUSR1)==1 &&
          sigprocmask(SIG_SETMASK,&saved,NULL)==0 && sched_setaffinity(0,sizeof(affinity),&affinity)==0,
          52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] restore mask/affinity");
    if (was_watchdog) { puts("[T006-SIGSUSPEND-GLIBC-WAKE-OLD] despertador de seguridad"); return 52; }
    CHECK(ret==-1 && err==EINTR && was_seen==SIGUSR1 && was_mask==10,
          52,"[T006-SIGSUSPEND-GLIBC-WAKE-FAIL] EINTR o handler");
    puts("[T006-SIGSUSPEND-GLIBC-WAKE-PASS] errno=EINTR hijo_vivo=1 sin_alarma=1 restore=1"); return 0;
}
int main(int argc,char **argv) {
    const char *arg=argc>1?argv[1]:"all"; int ret;
    if (!strcmp(arg,"pending")) return pending();
    if (!strcmp(arg,"wake")) return wake();
    if (strcmp(arg,"all")) return 64;
    if ((ret=pending()) || (ret=wake())) return ret;
    puts("[T006-SIGSUSPEND-GLIBC-PASS] pending=1 wake=1"); return 0;
}
