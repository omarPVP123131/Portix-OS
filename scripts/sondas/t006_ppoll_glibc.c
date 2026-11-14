/* Interfaz pública ppoll de glibc real: máscara y timespec const. */
#define _GNU_SOURCE
#include <errno.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
static volatile sig_atomic_t seen,watchdog,inside;
static void handler(int sig) {
    if(sig==SIGALRM){watchdog++;return;}
    sigset_t m;seen=sig;
    if(sigprocmask(SIG_SETMASK,NULL,&m)==0 && sigismember(&m,SIGUSR1)==1 &&
       sigismember(&m,SIGUSR2)==1 && sigismember(&m,64)==1 &&
       sigismember(&m,SIGTERM)==0 && sigismember(&m,SIGKILL)==0 && sigismember(&m,SIGSTOP)==0) inside=1;
}
static int install(int sig) {struct sigaction a;memset(&a,0,sizeof(a));a.sa_handler=handler;sigemptyset(&a.sa_mask);return sigaction(sig,&a,NULL);}
#define CHECK(c,n,m) do {if(!(c)){puts(m);return n;}}while(0)
static int pending(void) {
    sigset_t initial,saved,temp,after;sigemptyset(&initial);sigaddset(&initial,SIGUSR1);sigaddset(&initial,SIGTERM);sigaddset(&initial,64);
    sigemptyset(&temp);sigaddset(&temp,SIGUSR2);sigaddset(&temp,64);sigaddset(&temp,SIGKILL);sigaddset(&temp,SIGSTOP);
    CHECK(install(SIGUSR1)==0 && sigprocmask(SIG_SETMASK,&initial,&saved)==0,81,"[T006-PPOLL-GLIBC-PENDING-FAIL] setup");
    seen=inside=0;CHECK(kill(getpid(),SIGUSR1)==0,81,"[T006-PPOLL-GLIBC-PENDING-FAIL] kill");
    struct timespec t={0,300000000};errno=0;int rc=ppoll(NULL,0,&t,&temp),err=errno;
    if(rc==0 && seen==0){puts("[T006-PPOLL-GLIBC-PENDING-OLD] pendiente no interrumpio");return 81;}
    CHECK(rc==-1 && err==EINTR && seen==SIGUSR1 && inside==1 && t.tv_sec==0 && t.tv_nsec==300000000,
          81,"[T006-PPOLL-GLIBC-PENDING-FAIL] eintr/handler/const");
    CHECK(sigprocmask(SIG_SETMASK,NULL,&after)==0 && sigismember(&after,SIGUSR1)==1 &&
          sigismember(&after,SIGTERM)==1 && sigismember(&after,64)==1 && sigprocmask(SIG_SETMASK,&saved,NULL)==0,
          81,"[T006-PPOLL-GLIBC-PENDING-FAIL] restore");
    puts("[T006-PPOLL-GLIBC-PENDING-PASS] errno=EINTR mascara=1 shadow64=1 tiempo_const=1 restore=1");return 0;
}
static int timeout_case(void) {
    sigset_t empty;sigemptyset(&empty);struct timespec t={0,80000000};errno=0;
    CHECK(ppoll(NULL,0,&t,&empty)==0 && t.tv_sec==0 && t.tv_nsec==80000000,
          82,"[T006-PPOLL-GLIBC-TIME-FAIL] timeout o const");
    puts("[T006-PPOLL-GLIBC-TIME-PASS] timeout=1 tiempo_const=1");return 0;
}
static int wake(void) {
    cpu_set_t affinity,one;CPU_ZERO(&affinity);CPU_ZERO(&one);
    CHECK(sched_getaffinity(0,sizeof(affinity),&affinity)==0,83,"[T006-PPOLL-GLIBC-WAKE-FAIL] getaffinity");
    int cpu=-1;for(int i=0;i<CPU_SETSIZE;i++)if(CPU_ISSET(i,&affinity)){cpu=i;break;}
    CHECK(cpu>=0,83,"[T006-PPOLL-GLIBC-WAKE-FAIL] sin cpu");CPU_SET(cpu,&one);
    CHECK(sched_setaffinity(0,sizeof(one),&one)==0,83,"[T006-PPOLL-GLIBC-WAKE-FAIL] pin");
    sigset_t initial,saved,temp,after;sigemptyset(&initial);sigaddset(&initial,SIGUSR1);sigemptyset(&temp);
    CHECK(install(SIGUSR1)==0 && install(SIGALRM)==0 && sigprocmask(SIG_SETMASK,&initial,&saved)==0,
          83,"[T006-PPOLL-GLIBC-WAKE-FAIL] setup");seen=watchdog=0;
    int sv[2];CHECK(socketpair(AF_UNIX,SOCK_STREAM,0,sv)==0,83,"[T006-PPOLL-GLIBC-WAKE-FAIL] socketpair");
    pid_t parent=getpid(),child=fork();CHECK(child>=0,83,"[T006-PPOLL-GLIBC-WAKE-FAIL] fork");
    if(child==0){close(sv[0]);char c=0;if(read(sv[1],&c,1)!=1 || c!='G')_exit(90);
        struct timespec delay={0,200000000};if(nanosleep(&delay,NULL)!=0 || kill(parent,SIGUSR1)!=0)_exit(91);
        if(read(sv[1],&c,1)!=1 || c!='A')_exit(92);
        _exit(0);
    }
    close(sv[1]);alarm(4);char c='G';CHECK(write(sv[0],&c,1)==1,83,"[T006-PPOLL-GLIBC-WAKE-FAIL] handshake");
    puts("[T006-PPOLL-GLIBC-WAKE-READY] hijo vivo");fflush(stdout);
    struct pollfd p={sv[0],POLLIN,0};struct timespec t={1,0};errno=0;int rc=ppoll(&p,1,&t,&temp),err=errno;
    int got=seen,alarm_seen=watchdog;alarm(0);c='A';ssize_t ack=write(sv[0],&c,1);int status=-1;
    pid_t waited;do{waited=waitpid(child,&status,0);}while(waited<0 && errno==EINTR);close(sv[0]);
    CHECK(ack==1 && waited==child && WIFEXITED(status) && WEXITSTATUS(status)==0 && !alarm_seen &&
          sigprocmask(SIG_SETMASK,NULL,&after)==0 && sigismember(&after,SIGUSR1)==1 &&
          sigprocmask(SIG_SETMASK,&saved,NULL)==0 && sched_setaffinity(0,sizeof(affinity),&affinity)==0,
          83,"[T006-PPOLL-GLIBC-WAKE-FAIL] hijo/restore/alarma");
    if(rc==0 && got==0){puts("[T006-PPOLL-GLIBC-WAKE-OLD] senal no interrumpio");return 83;}
    CHECK(rc==-1 && err==EINTR && got==SIGUSR1 && t.tv_sec==1 && t.tv_nsec==0,
          83,"[T006-PPOLL-GLIBC-WAKE-FAIL] eintr/const");
    puts("[T006-PPOLL-GLIBC-WAKE-PASS] errno=EINTR hijo=0 tiempo_const=1 restore=1");return 0;
}
int main(int argc,char **argv) {
    const char *a=argc>1?argv[1]:"all";int rc;
    if(!strcmp(a,"time"))return timeout_case();
    if(!strcmp(a,"pending"))return pending();
    if(!strcmp(a,"wake"))return wake();
    if(strcmp(a,"all"))return 84;
    if((rc=timeout_case()) || (rc=pending()) || (rc=wake()))return rc;
    puts("[T006-PPOLL-GLIBC-PASS] time=1 pending=1 wake=1");return 0;
}
