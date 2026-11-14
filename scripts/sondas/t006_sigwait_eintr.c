/* Una señal capturada, no bloqueada y ajena al conjunto de rt_sigtimedwait
 * debe producir EINTR y ejecutar su manejador. Sin macro registra por ABI
 * Linux; PORTIX_NATIVE_ACTION conserva el control de la ABI nativa. */
typedef unsigned long u64;
typedef unsigned int u32;
struct timespec64 { long sec, nsec; };
static volatile int received;
static void handler(int sig) { received=sig; }
static long sc6(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d, r8 __asm__("r8")=e, r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
#ifdef PORTIX_NATIVE_ACTION
struct native_action { u64 handler; u32 flags, pad; u64 mask; };
static long native6(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d, r8 __asm__("r8")=e, r9 __asm__("r9")=f;
    long r; __asm__ volatile("int $0x80":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static long install_handler(void) {
    struct native_action act={(u64)handler,0,0,0}; return native6(73,12,(long)&act,0,0,0,0);
}
#else
struct linux_action { u64 handler,flags,restorer,mask; };
__attribute__((naked)) static void restore(void) { __asm__ volatile("mov $15,%rax; syscall; ud2"); }
static long install_handler(void) {
    struct linux_action act={(u64)handler,0x04000000UL,(u64)restore,0};
    return sc6(13,12,(long)&act,0,8,0,0);
}
#endif
static void msg(const char *s) { u64 n=0; while(s[n])n++; sc6(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int c) { sc6(60,c,0,0,0,0,0); for(;;){} }
#define CHECK(c,code,s) do { if(!(c)) {msg(s "\n"); done(code);} } while(0)
__attribute__((noreturn, used)) void t006_entry(void) {
    CHECK(install_handler()==0,50,"[T006-SIGWAITEINTR-FAIL] disposition");
    u64 wanted=1UL<<9, oldmask=0;
    CHECK(sc6(14,0,(long)&wanted,(long)&oldmask,8,0,0)==0,51,"[T006-SIGWAITEINTR-FAIL] mask");
    int sv[2]={-1,-1};
    CHECK(sc6(53,1,1,0,(long)sv,0,0)==0,52,"[T006-SIGWAITEINTR-FAIL] socketpair");
    long parent=sc6(39,0,0,0,0,0,0), child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0,53,"[T006-SIGWAITEINTR-FAIL] fork");
    if (child==0) {
        sc6(3,sv[0],0,0,0,0,0); char c=0;
        if (sc6(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G') done(90);
        struct timespec64 delay={0,200000000};
        if (sc6(35,(long)&delay,0,0,0,0,0)!=0 || sc6(62,parent,12,0,0,0,0)!=0) done(91);
        c=0; if (sc6(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='A') done(92);
        sc6(3,sv[1],0,0,0,0,0); done(0);
    }
    sc6(3,sv[1],0,0,0,0,0); char c='G';
    CHECK(sc6(1,sv[0],(long)&c,1,0,0,0)==1,54,"[T006-SIGWAITEINTR-FAIL] handshake");
    msg("[T006-SIGWAITEINTR-READY] caught_usr2=1 blocked_usr1=1 peer_alive=1\n");
    struct timespec64 timeout={2,0}; u64 info[16]={0};
    long got=sc6(128,(long)&wanted,(long)info,(long)&timeout,8,0,0); int seen=received;
    c='A'; CHECK(sc6(1,sv[0],(long)&c,1,0,0,0)==1,55,"[T006-SIGWAITEINTR-FAIL] ack");
    int st=-1; long w; do { w=sc6(61,child,(long)&st,0,0,0,0); } while(w==-4);
    CHECK(w==child && st==0,56,"[T006-SIGWAITEINTR-FAIL] hijo");
    CHECK(got==-4 && seen==12,61,"[T006-SIGWAITEINTR-FAIL] EINTR/handler");
    CHECK(sc6(14,2,(long)&oldmask,0,8,0,0)==0,62,"[T006-SIGWAITEINTR-FAIL] restaurar");
    sc6(3,sv[0],0,0,0,0,0);
    msg("[T006-SIGWAITEINTR-PASS] eintr=1 handler=1 excluded_set=1 hijo=0\n"); done(0);
}
__asm__(".global _start\n_start:\n andq $-16,%rsp\n call t006_entry\n ud2\n");
