/* T-006: select/pselect genéricos, pipes, esperas, señales y stdin real.
 * Syscalls Linux x86-64 para las máscaras; el handler se registra mediante la
 * ABI nativa y se cotejan además la máscara y pendiente nativas. */
typedef unsigned long u64;
typedef unsigned int u32;
struct timepair { long sec, subsec; };
struct sigarg { u64 ptr, size; };
struct native_sigaction { u64 handler; u32 flags, pad; u64 mask; };
static volatile int received;
static volatile u64 handler_mask;

static long sc6(long n, long a, long b, long c, long d, long e, long f) {
    register long r10 __asm__("r10")=d, r8 __asm__("r8")=e, r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static long sc3(long n,long a,long b,long c) { return sc6(n,a,b,c,0,0,0); }
static long native6(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d, r8 __asm__("r8")=e, r9 __asm__("r9")=f;
    long r; __asm__ volatile("int $0x80":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static void msg(const char *s) { u64 n=0; while(s[n]) n++; sc3(1,2,(long)s,n); }
__attribute__((noreturn)) static void done(int code) { sc3(60,code,0,0); for(;;){} }
__attribute__((noreturn)) static void fail(int code,const char *s) { msg(s); done(code); }
static void signal_handler(int sig) {
    u64 mask=0;
    sc6(14,2,0,(long)&mask,8,0,0);
    handler_mask=mask;
    received=sig;
}
static long now_ns(void) {
    struct timepair ts={0,0};
    if(sc3(228,1,(long)&ts,0)!=0) return -1;
    return ts.sec*1000000000L+ts.subsec;
}
#define CHECK(c,n,s) do { if(!(c)) fail(n,"[T006-SELECT-FAIL] " s "\n"); } while(0)
/* La entrada ELF no es una llamada C: alinear antes del call evita que GCC
 * genere movaps sobre una pila desplazada 8 bytes (también en Linux). */
__attribute__((noreturn, used)) void t006_entry(void) {
    int pipefd[2]={-1,-1};
    CHECK(sc3(22,(long)pipefd,0,0)==0,1,"pipe");
    int rd=pipefd[0], wr=pipefd[1];
    u64 reads=1UL<<rd, writes=1UL<<wr, except=(1UL<<rd)|(1UL<<wr);
    struct timepair tv={0,0};
    long n=sc6(23,wr+1,(long)&reads,(long)&writes,(long)&except,(long)&tv,0);
    CHECK(n==1 && reads==0 && writes==(1UL<<wr) && except==0,2,"conjuntos vacios/escritura");
    char byte='Q'; CHECK(sc3(1,wr,(long)&byte,1)==1,3,"pipe write");
    reads=1UL<<rd; writes=1UL<<wr; tv.sec=tv.subsec=0;
    n=sc6(23,wr+1,(long)&reads,(long)&writes,0,(long)&tv,0);
    CHECK(n==2 && reads==(1UL<<rd) && writes==(1UL<<wr),4,"read/write listos");
    byte=0; CHECK(sc3(0,rd,(long)&byte,1)==1 && byte=='Q',5,"pipe read");
    CHECK(sc3(3,wr,0,0)==0,6,"pipe close");
    reads=1UL<<rd; tv.sec=tv.subsec=0;
    n=sc6(23,rd+1,(long)&reads,0,0,(long)&tv,0);
    CHECK(n==1 && reads==(1UL<<rd),7,"POLLHUP legible EOF");
    sc3(3,rd,0,0);
    reads=1UL<<31; tv.sec=tv.subsec=0;
    CHECK(sc6(23,32,(long)&reads,0,0,(long)&tv,0)==-9,8,"EBADF");
    CHECK(sc6(23,-1,0,0,0,(long)&tv,0)==-22,9,"nfds negativo");
    CHECK(sc6(23,1,1,0,0,(long)&tv,0)==-14,10,"fdset EFAULT");
    tv.sec=-1; tv.subsec=0;
    CHECK(sc6(23,0,0,0,0,(long)&tv,0)==-22,11,"timeval negativo");
    tv.sec=0; tv.subsec=1000000;
    CHECK(sc6(23,0,0,0,0,(long)&tv,0)==-22,12,"timeval invalido");
    struct timepair ts={0,1000000000};
    CHECK(sc6(270,0,0,0,0,(long)&ts,0)==-22,13,"timespec invalido");
    /* La prueba nativa 1129 usa plazos explícitos: NULL sería infinito. */
    tv.sec=tv.subsec=0; ts.sec=ts.subsec=0;
    CHECK(native6(309,0,0,0,0,(long)&tv,0)==0 &&
          native6(310,0,0,0,0,(long)&ts,0)==0,33,"zero timeout ABI nativa");
    tv.sec=0; tv.subsec=50000;
    long begin=now_ns(); n=sc6(23,0,0,0,0,(long)&tv,0); long end=now_ns();
    CHECK(n==0 && begin>=0 && end-begin>=30000000L && end-begin<3000000000L && tv.sec==0 && tv.subsec==0,14,"plazo real zero nfds");

    CHECK(sc3(22,(long)pipefd,0,0)==0,15,"pipe bloqueante");
    rd=pipefd[0]; wr=pipefd[1];
    long pid=sc3(57,0,0,0);
    CHECK(pid>=0,16,"fork");
    if(pid==0) {
        sc3(3,rd,0,0);
        struct timepair delay={0,80000000}; sc3(35,(long)&delay,0,0);
        char b='W'; long z=sc3(1,wr,(long)&b,1); sc3(3,wr,0,0); done(z==1?0:90);
    }
    sc3(3,wr,0,0); reads=1UL<<rd;
    n=sc6(23,rd+1,(long)&reads,0,0,0,0); /* NULL = espera infinita */
    byte=0;
    CHECK(n==1 && reads==(1UL<<rd) && sc3(0,rd,(long)&byte,1)==1 && byte=='W',17,"espera infinita y despertar");
    int status=-1;
    CHECK(sc6(61,pid,(long)&status,0,0,0,0)==pid && status==0,18,"wait hijo");
    sc3(3,rd,0,0);
    msg("[T006-SELECT-PIPE-PASS] readiness=1 eof=1 timeout=1 wake=1 errno=1\n");

    struct native_sigaction sa={(u64)signal_handler,0,0,0};
    CHECK(native6(73,10,(long)&sa,0,0,0,0)==0,19,"sigaction nativo");
    const u64 oldmask=(1UL<<9)|(1UL<<14)|(1UL<<63); /* USR1 + TERM + bit 64 */
    u64 set=oldmask, observed=0, native_pending=0, native_mask=0;
    CHECK(sc6(14,2,(long)&set,0,8,0,0)==0,20,"mascara Linux inicial");
    CHECK(native6(74,2,0,(long)&native_mask,0,0,0)==0 &&
          native_mask==((oldmask<<1)|(oldmask>>63)),
          34,"mascara Linux corresponde a ABI nativa y sombra 64");
    CHECK(sc3(62,sc3(39,0,0,0),10,0)==0,21,"senal pendiente");
    CHECK(native6(324,(long)&native_pending,8,0,0,0,0)==0 && (native_pending&(1UL<<10)),
          35,"rt_sigpending nativo real");
    u64 linuxmask=1UL<<9; /* Linux SIGUSR1 usa el bit 9 */
    struct sigarg sig={(u64)&linuxmask,8};
    ts.sec=0; ts.subsec=40000000;
    n=sc6(270,0,0,0,0,(long)&ts,(long)&sig);
    CHECK(n==0 && received==0 && ts.sec==0 && ts.subsec==0,22,"mascara temporal bloquea");
    CHECK(sc6(14,2,0,(long)&observed,8,0,0)==0 && observed==oldmask,23,"mascara Linux restaurada tras timeout");
    linuxmask=1UL<<11; /* SIGUSR2 bloqueada temporalmente; SIGUSR1 entregable */
    ts.sec=1; ts.subsec=0;
    n=sc6(270,0,0,0,0,(long)&ts,(long)&sig);
    CHECK(n==-4 && received==10,24,"EINTR y manejador");
    CHECK((handler_mask&(1UL<<9)) && (handler_mask&(1UL<<11)) && !(handler_mask&(1UL<<14)),25,"mascara Linux durante manejador");
    observed=0;
    CHECK(sc6(14,2,0,(long)&observed,8,0,0)==0 && observed==oldmask,26,"mascara Linux restaurada tras manejador");
    set=0; CHECK(sc6(14,2,(long)&set,0,8,0,0)==0,27,"restaurar mascara inicial");
    sig.size=7; ts.sec=ts.subsec=0;
    CHECK(sc6(270,0,0,0,0,(long)&ts,(long)&sig)==-22,28,"sigsetsize Linux");
    sig.size=8; linuxmask=1UL<<63; observed=~0UL;
    CHECK(sc6(270,0,0,0,0,(long)&ts,(long)&sig)==0 &&
          sc6(14,2,0,(long)&observed,8,0,0)==0 && observed==0,
          29,"bit 64 en mascara temporal y restauracion");
    sig.size=7;
    CHECK(native6(310,0,0,0,0,(long)&ts,(long)&sig)==-22,30,"sexto argumento pselect nativo");
    msg("[T006-SELECT-SIGNAL-PASS] mask_linux=1 native_pending=1 timeout=1 eintr=1 handler=1 restore=1 mask64=1\n");

    reads=1; ts.sec=ts.subsec=0;
    n=sc6(270,1,(long)&reads,0,0,(long)&ts,0);
    CHECK(n==0 && reads==0,31,"stdin deberia estar vacio");
    msg("[T006-SELECT-STDIN-READY] enviar X\n");
    reads=1; ts.sec=4; ts.subsec=0;
    n=sc6(270,1,(long)&reads,0,0,(long)&ts,0);
    byte=0;
    CHECK(n==1 && reads==1 && sc3(0,0,(long)&byte,1)==1 && byte=='X',32,"stdin real y despierto");
    msg("[T006-SELECT-PASS] pipe=1 eof=1 timeout=1 wake=1 errno=1 mask=1 signal=1 stdin=1\n");
    done(0);
}
__asm__(".global _start\n"
        "_start:\n"
        "andq $-16,%rsp\n"
        "call t006_entry\n"
        "ud2\n");
