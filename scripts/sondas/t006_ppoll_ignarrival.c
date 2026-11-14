/* RT ignorada no bloqueada que llega DURANTE ppoll/poll. Misma CPU y
 * handshake; otro proceso envía 40 señales y después SIGUSR1. No pretende
 * certificar carreras SMP ni probar todas las disposiciones. */
typedef unsigned long u64;
struct action { u64 handler, flags, restorer, mask; };
struct ts { long sec, nsec; };
#define RESTORER 0x04000000UL
#define USR1 (1UL<<9)
static long sc(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static void msg(const char *s) { u64 n=0; while(s[n])n++; sc(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int c) { sc(60,c,0,0,0,0,0); for (;;) {} }
#define CHECK(c,m) do { if (!(c)) { msg(m "\n"); return 64; } } while (0)
__attribute__((naked,noinline,used)) static void restore(void) { __asm__ volatile("mov $15,%rax; syscall; ud2"); }
static volatile int seen,watchdog;
static void handler(int sig) { if(sig==14) watchdog++; else seen=sig; }
static long action(int sig,u64 disp) { struct action a={disp,RESTORER,(u64)restore,0}; return sc(13,sig,(long)&a,0,8,0,0); }
static int pin(u64 *saved) { u64 one[16]={0}; if(sc(204,0,sizeof(one),(long)saved,0,0,0)<8)return 0; for(int i=0;i<16;i++) if(saved[i]){one[i]=saved[i]&(~saved[i]+1);return sc(203,0,sizeof(one),(long)one,0,0,0)==0;}return 0; }
static int same(const char *a,const char *b) {while(*a && *a==*b){a++;b++;}return *a==*b;}
/* kind: 0 ppoll con máscara, 1 ppoll sin máscara, 2 poll. */
static int run(int kind) {
    u64 affinity[16]={0}, initial=kind==0?USR1:0, blocked=USR1|(1UL<<33), rt=1UL<<33, saved=0, temp=0, after=0;
    seen=watchdog=0;
    CHECK(pin(affinity) && action(34,1)==0 && action(10,(u64)handler)==0 && action(14,(u64)handler)==0 &&
          sc(14,2,(long)&blocked,(long)&saved,8,0,0)==0,"[T006-PPOLL-IGA-FAIL] setup");
    /* SIG_IGN bloqueada sí se conserva para una espera síncrona explícita. */
    long self=sc(39,0,0,0,0,0,0); struct ts zero={0,0};
    CHECK(self>0 && sc(62,self,34,0,0,0,0)==0 && sc(62,self,34,0,0,0,0)==0 &&
          sc(128,(long)&rt,0,(long)&zero,8,0,0)==34 &&
          sc(128,(long)&rt,0,(long)&zero,8,0,0)==34 &&
          sc(128,(long)&rt,0,(long)&zero,8,0,0)==-11 &&
          sc(14,2,(long)&initial,0,8,0,0)==0,"[T006-PPOLL-IGA-FAIL] ign_bloqueada_sigwait");
    msg("[T006-PPOLL-IGA-BLOCKED-PASS] sigtimedwait=2 cola_vacia=1\n");
    int sv[2]={-1,-1}; CHECK(sc(53,1,1,0,(long)sv,0,0)==0,"[T006-PPOLL-IGA-FAIL] socketpair");
    long parent=sc(39,0,0,0,0,0,0), child=sc(57,0,0,0,0,0,0);
    CHECK(child>=0,"[T006-PPOLL-IGA-FAIL] fork");
    if (child==0) {
        sc(3,sv[0],0,0,0,0,0); char c=0;
        if(sc(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G') done(90);
        struct ts t={0,200000000}; if(sc(35,(long)&t,0,0,0,0,0)!=0) done(92);
        int failed=0; for(int i=0;i<40;i++) if(sc(62,parent,34,0,0,0,0)!=0) failed++;
        if(sc(62,parent,10,0,0,0,0)!=0) done(93);
        done(failed?91:0);
    }
    sc(3,sv[1],0,0,0,0,0); sc(37,4,0,0,0,0,0); char c='G';
    CHECK(sc(1,sv[0],(long)&c,1,0,0,0)==1,"[T006-PPOLL-IGA-FAIL] handshake");
    if(kind==0)msg("[T006-PPOLL-IGA-MASK-READY] esperando RT ignoradas del hijo\n");
    else if(kind==1)msg("[T006-PPOLL-IGA-NOMASK-READY] esperando RT ignoradas del hijo\n");
    else msg("[T006-PPOLL-IGA-POLL-READY] esperando RT ignoradas del hijo\n");
    struct ts timeout={2,0};
    long ret=kind==2?sc(7,0,0,2000,0,0,0):sc(271,0,0,(long)&timeout,kind==0?(long)&temp:0,8,0);
    sc(37,0,0,0,0,0,0);
    int status=-1; long waited; do { waited=sc(61,child,(long)&status,0,0,0,0); } while(waited==-4);
    sc(3,sv[0],0,0,0,0,0);
    CHECK(ret==-4 && seen==10 && !watchdog && waited==child && sc(14,2,0,(long)&after,8,0,0)==0 &&
          after==initial && sc(14,2,(long)&saved,0,8,0,0)==0 && sc(203,0,sizeof(affinity),(long)affinity,0,0,0)==0,
          "[T006-PPOLL-IGA-FAIL] espera/restore/watchdog");
    if(status==(91<<8)) { msg("[T006-PPOLL-IGA-OLD] RT ignoradas agotaron cola durante espera\n"); return 63; }
    CHECK(status==0,"[T006-PPOLL-IGA-FAIL] salida de hijo");
    if(kind==0)msg("[T006-PPOLL-IGA-MASK-PASS] envios=40 ignoradas=1 despertar=1 restore=1\n");
    else if(kind==1)msg("[T006-PPOLL-IGA-NOMASK-PASS] envios=40 ignoradas=1 despertar=1 restore=1\n");
    else msg("[T006-PPOLL-IGA-POLL-PASS] envios=40 ignoradas=1 despertar=1 restore=1\n");
    return 0;
}
__attribute__((noreturn,used)) void c_start(u64 *sp) {
    const char *arg=sp[0]>1?(const char*)sp[2]:"all";int r;
    if(same(arg,"mask"))r=run(0);else if(same(arg,"nomask"))r=run(1);else if(same(arg,"poll"))r=run(2);
    else if(same(arg,"all")){if(!(r=run(0)) && !(r=run(1)) && !(r=run(2)))msg("[T006-PPOLL-IGA-PASS] mask=1 nomask=1 poll=1\n");}
    else {msg("[T006-PPOLL-IGA-FAIL] argumento\n");r=64;}done(r);
}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
