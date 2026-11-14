/* Control dirigido: una señal BLOQUEADA pendiente no puede convertir una
 * lectura bloqueante de socketpair en EOF. El binario normal usa sólo Linux;
 * -DPORTIX_NATIVE_MASK permite el control anterior v40, cuya nr 14 era errónea. */
typedef unsigned long u64;
struct timespec64 { long sec, nsec; };
static long sc6(long n, long a, long b, long c, long d, long e, long f) {
    register long r10 __asm__("r10")=d, r8 __asm__("r8")=e, r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
#ifdef PORTIX_NATIVE_MASK
static long native6(long n, long a, long b, long c, long d, long e, long f) {
    register long r10 __asm__("r10")=d, r8 __asm__("r8")=e, r9 __asm__("r9")=f;
    long r; __asm__ volatile("int $0x80":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
#endif
static void msg(const char *s) { u64 n=0; while(s[n]) n++; sc6(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int c) { sc6(60,c,0,0,0,0,0); for(;;){} }
static long now_ns(void) {
    struct timespec64 ts={0,0};
    return sc6(228,1,(long)&ts,0,0,0,0)==0 ? ts.sec*1000000000L+ts.nsec : -1;
}
#define CHECK(c, code, text) do { if (!(c)) { msg(text "\n"); done(code); } } while (0)
__attribute__((noreturn, used)) void t006_entry(void) {
#ifdef PORTIX_NATIVE_MASK
    u64 mask=1UL<<10, pending=0;
    CHECK(native6(74,0,(long)&mask,0,0,0,0)==0, 50, "[T006-SOCKSIG-FAIL] bloqueo nativo");
#else
    u64 mask=1UL<<9, pending=0;
    CHECK(sc6(14,0,(long)&mask,0,8,0,0)==0, 50, "[T006-SOCKSIG-FAIL] bloqueo Linux");
#endif
    long self=sc6(39,0,0,0,0,0,0);
    CHECK(self>0 && sc6(62,self,10,0,0,0,0)==0, 51, "[T006-SOCKSIG-FAIL] kill");
#ifdef PORTIX_NATIVE_MASK
    CHECK(native6(75,(long)&pending,0,0,0,0,0)==0 && (pending&mask),
          52, "[T006-SOCKSIG-FAIL] pending nativo");
#else
    CHECK(sc6(127,(long)&pending,8,0,0,0,0)==0 && (pending&mask),
          52, "[T006-SOCKSIG-FAIL] pending Linux");
#endif
    int sv[2]={-1,-1};
    CHECK(sc6(53,1,1,0,(long)sv,0,0)==0, 53, "[T006-SOCKSIG-FAIL] socketpair");
    long flags=sc6(72,sv[0],3,0,0,0,0); /* F_GETFL */
    char empty=0;
    CHECK(flags>=0 && sc6(72,sv[0],4,flags|0x800,0,0,0)==0 &&
          sc6(0,sv[0],(long)&empty,1,0,0,0)==-11 &&
          sc6(72,sv[0],4,flags,0,0,0)==0,
          56, "[T006-SOCKSIG-FAIL] O_NONBLOCK/EAGAIN");
    long child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0, 54, "[T006-SOCKSIG-FAIL] fork");
    if (child==0) {
        char c=0;
        sc6(3,sv[0],0,0,0,0,0);
        if (sc6(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G') done(90);
        struct timespec64 delay={0,200000000};
        if (sc6(35,(long)&delay,0,0,0,0,0)!=0) done(91);
        c='H'; if (sc6(1,sv[1],(long)&c,1,0,0,0)!=1) done(92);
        sc6(3,sv[1],0,0,0,0,0); done(0);
    }
    sc6(3,sv[1],0,0,0,0,0);
    char go='G', byte=0;
    CHECK(sc6(1,sv[0],(long)&go,1,0,0,0)==1, 55, "[T006-SOCKSIG-FAIL] enviar sincronizacion");
    msg("[T006-SOCKSIG-READY] blocked_pending=1 writer_alive=1\n");
    long begin=now_ns();
    long got=sc6(0,sv[0],(long)&byte,1,0,0,0), end=now_ns();
    /* Incluso en el control negativo, esperar al hijo demuestra que el par
     * seguia vivo y que envio H; conservar el resultado original de read. */
    int status=-1;
    CHECK(sc6(61,child,(long)&status,0,0,0,0)==child && status==0,
          64, "[T006-SOCKSIG-FAIL] wait hijo");
    if (got==0) { msg("[T006-SOCKSIG-FAIL] EOF falso con escritor vivo y senal bloqueada\n"); done(61); }
    if (got==-4) { msg("[T006-SOCKSIG-FAIL] EINTR falso con senal bloqueada\n"); done(62); }
    CHECK(got==1 && byte=='H' && begin>=0 && end-begin>=80000000L && end-begin<3000000000L,
          63, "[T006-SOCKSIG-FAIL] datos/espera");
    CHECK(sc6(0,sv[0],(long)&byte,1,0,0,0)==0, 65, "[T006-SOCKSIG-FAIL] EOF real al cerrar par");
    sc6(3,sv[0],0,0,0,0,0);
    msg("[T006-SOCKSIG-PASS] bloqueada=1 sin_eof_falso=1 despertar=1 byte=H hijo=0 eagain=1 eof_real=1\n");
    done(0);
}
__asm__(".global _start\n"
        "_start:\n"
        "andq $-16,%rsp\n"
        "call t006_entry\n"
        "ud2\n");
