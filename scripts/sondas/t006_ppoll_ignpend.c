/* ppoll con máscara temporal: dos ignoradas pendientes y descarte de instancias RT ignoradas.
 * Alarm es la señal capturada esperada, no un criterio de timeout. */
typedef unsigned long u64;
struct action { u64 handler, flags, restorer, mask; };
#define SA_RESTORER 0x04000000UL
#define USR1 (1UL<<9)
#define USR2 (1UL<<11)
#define RT34 (1UL<<33)
static long sc(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static void msg(const char *s) { u64 n=0; while(s[n])n++; sc(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int c) { sc(60,c,0,0,0,0,0); for (;;) {} }
static int same(const char *a,const char *b) { while(*a && *a==*b){a++;b++;} return *a==*b; }
#define CHECK(c,code,m) do { if (!(c)) {msg(m "\n");return code;} } while(0)
__attribute__((naked,noinline,used)) static void restore(void) { __asm__ volatile("mov $15,%rax; syscall; ud2"); }
static volatile int seen;
static void handler(int sig) {seen=sig;}
static long action(int sig,u64 disp) { struct action a={disp,SA_RESTORER,(u64)restore,0}; return sc(13,sig,(long)&a,0,8,0,0); }
struct ts { long sec, nsec; };
static long mask(int how,u64 *s,u64 *old) { return sc(14,how,(long)s,(long)old,8,0,0); }
static int multi(void) {
    u64 initial=USR1|USR2,saved=0,pending=0,temp=0,after=0;
    CHECK(mask(2,&initial,&saved)==0 && action(10,1)==0 && action(12,1)==0 && action(14,(u64)handler)==0,61,"[T006-PPOLL-IGM-FAIL] setup");
    long pid=sc(39,0,0,0,0,0,0);
    CHECK(pid>0 && sc(62,pid,10,0,0,0,0)==0 && sc(62,pid,12,0,0,0,0)==0 &&
          sc(127,(long)&pending,8,0,0,0,0)==0 && (pending&(USR1|USR2))==(USR1|USR2),
          61,"[T006-PPOLL-IGM-FAIL] pendientes");
    seen=0; sc(37,1,0,0,0,0,0); struct ts timeout={2,0}; long ret=sc(271,0,0,(long)&timeout,(long)&temp,8,0); sc(37,0,0,0,0,0,0);
    if (ret==-4 && seen==0) {msg("[T006-PPOLL-IGM-OLD] dos ignoradas interrumpieron antes de SIGALRM\n"); return 61;}
    CHECK(ret==-4 && seen==14 && mask(2,0,&after)==0 && after==initial && mask(2,&saved,0)==0,
          61,"[T006-PPOLL-IGM-FAIL] handler o restore");
    msg("[T006-PPOLL-IGM-PASS] dos_ignoradas=1 alarma_capturada=1 restore=1\n"); return 0;
}
static int rtqueue(void) {
    u64 initial=RT34,saved=0,temp=0,after=0,pending=0;
    CHECK(mask(2,&initial,&saved)==0 && action(34,1)==0 && action(14,(u64)handler)==0,
          62,"[T006-PPOLL-IGRT-FAIL] setup");
    long pid=sc(39,0,0,0,0,0,0);
    CHECK(pid>0 && sc(62,pid,34,0,0,0,0)==0 && sc(62,pid,34,0,0,0,0)==0 &&
          sc(127,(long)&pending,8,0,0,0,0)==0 && (pending&RT34),62,"[T006-PPOLL-IGRT-FAIL] pendientes");
    seen=0; sc(37,1,0,0,0,0,0); struct ts timeout={2,0}; long ret=sc(271,0,0,(long)&timeout,(long)&temp,8,0); sc(37,0,0,0,0,0,0);
    CHECK(ret==-4 && seen==14 && mask(2,0,&after)==0 && after==initial,
          62,"[T006-PPOLL-IGRT-FAIL] espera/restore");
    for (int i=0;i<32;i++) if (sc(62,pid,34,0,0,0,0)!=0) {
        msg("[T006-PPOLL-IGRT-OLD] instancias ignoradas ocuparon cola\n"); return 62;
    }
    CHECK(mask(2,&saved,0)==0,62,"[T006-PPOLL-IGRT-FAIL] mascara final");
    msg("[T006-PPOLL-IGRT-PASS] descartadas=2 capacidad_posterior=32 restore=1\n"); return 0;
}
__attribute__((noreturn,used)) void c_start(u64 *sp) {
    const char *arg=sp[0]>1?(const char*)sp[2]:"all"; int r=0;
    if (same(arg,"multi")) r=multi(); else if (same(arg,"rtqueue")) r=rtqueue();
    else if (same(arg,"all")) {if (!(r=multi()) && !(r=rtqueue())) msg("[T006-PPOLL-IGP-PASS] multi=1 rtqueue=1\n");}
    else {msg("[T006-PPOLL-IGP-FAIL] argumento\n");r=64;} done(r);
}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
