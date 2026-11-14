/* SIGUSR1 ignorada mientras read(socketpair) espera: la lectura debe seguir
 * bloqueada hasta el byte. Sin macro usa la disposición Linux; con
 * PORTIX_NATIVE_ACTION conserva el control de la ABI nativa. */
typedef unsigned long u64;
typedef unsigned int u32;
struct timespec64 { long sec, nsec; };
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
static long install_ignore(void) {
    struct native_action act={1,0,0,0}; /* SIG_IGN */
    return native6(73,10,(long)&act,0,0,0,0);
}
#else
struct linux_action { u64 handler,flags,restorer,mask; };
static long install_ignore(void) {
    struct linux_action act={1,0,0,0}; /* SIG_IGN */
    return sc6(13,10,(long)&act,0,8,0,0);
}
#endif
static void msg(const char *s) { u64 n=0; while(s[n])n++; sc6(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int c) { sc6(60,c,0,0,0,0,0); for(;;){} }
#define CHECK(c,code,s) do { if(!(c)) {msg(s "\n"); done(code);} } while(0)
__attribute__((noreturn, used)) void t006_entry(void) {
    CHECK(install_ignore()==0,50,"[T006-SOCKIGN-FAIL] disposition");
    int sv[2]={-1,-1};
    CHECK(sc6(53,1,1,0,(long)sv,0,0)==0,51,"[T006-SOCKIGN-FAIL] socketpair");
    long parent=sc6(39,0,0,0,0,0,0), child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0,52,"[T006-SOCKIGN-FAIL] fork");
    if (child==0) {
        sc6(3,sv[0],0,0,0,0,0);
        char c=0;
        if (sc6(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G') done(90);
        struct timespec64 delay={0,150000000};
        if (sc6(35,(long)&delay,0,0,0,0,0)!=0 || sc6(62,parent,10,0,0,0,0)!=0) done(91);
        if (sc6(35,(long)&delay,0,0,0,0,0)!=0) done(92);
        c='H'; if (sc6(1,sv[1],(long)&c,1,0,0,0)!=1) done(93);
        c=0; if (sc6(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='A') done(94);
        sc6(3,sv[1],0,0,0,0,0); done(0);
    }
    sc6(3,sv[1],0,0,0,0,0);
    char c='G';
    CHECK(sc6(1,sv[0],(long)&c,1,0,0,0)==1,53,"[T006-SOCKIGN-FAIL] handshake");
    msg("[T006-SOCKIGN-READY] ignored=1 peer_alive=1\n");
    c=0; long got=sc6(0,sv[0],(long)&c,1,0,0,0); char observed=c;
    c='A'; CHECK(sc6(1,sv[0],(long)&c,1,0,0,0)==1,54,"[T006-SOCKIGN-FAIL] ack");
    int st=-1; long w;
    do { w=sc6(61,child,(long)&st,0,0,0,0); } while(w==-4);
    CHECK(w==child && st==0,55,"[T006-SOCKIGN-FAIL] hijo");
    if(got==0) { msg("[T006-SOCKIGN-FAIL] EOF falso por senal ignorada\n"); done(61); }
    if(got==-4) { msg("[T006-SOCKIGN-FAIL] EINTR falso por senal ignorada\n"); done(62); }
    CHECK(got==1 && observed=='H',63,"[T006-SOCKIGN-FAIL] byte");
    sc6(3,sv[0],0,0,0,0,0);
    msg("[T006-SOCKIGN-PASS] ignored=1 no_eof=1 no_eintr=1 byte=H hijo=0\n"); done(0);
}
__asm__(".global _start\n_start:\n andq $-16,%rsp\n call t006_entry\n ud2\n");
