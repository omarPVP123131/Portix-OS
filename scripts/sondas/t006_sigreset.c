/* T-006: SA_RESETHAND Linux x86-64 con el mismo ELF estático en host/Portix.
 * Casos dirigidos de disposición, máscara, segunda entrega, SA_NODEFER y
 * excepción síncrona. No certifica carreras ni el resto de flags/ucontext. */
typedef unsigned long u64;
struct ka { u64 handler, flags, restorer, mask; };
#define SA_RESTORER  0x04000000UL
#define SA_NODEFER   0x40000000UL
#define SA_RESETHAND 0x80000000UL
#define USR1 (1UL << 9)
#define USR2 (1UL << 11)

static long sc6(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d, r8 __asm__("r8")=e, r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static void msg(const char *s) { u64 n=0; while(s[n]) n++; sc6(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int code) { sc6(60,code,0,0,0,0,0); for (;;) {} }
static int same(const char *a,const char *b) { while(*a && *a==*b){a++;b++;} return *a==*b; }
static long act(int sig,const struct ka *a,struct ka *old) { return sc6(13,sig,(long)a,(long)old,8,0,0); }
#define CHECK(c,code,marker) do { if (!(c)) { msg(marker "\n"); return code; } } while(0)

static volatile int mode, calls, seen_default, seen_flags, seen_restorer, seen_action_mask, seen_handler_mask;
__attribute__((naked,noinline,used)) static void restore(void) { __asm__ volatile("mov $15,%rax; syscall; ud2"); }

static void handler(int sig) {
    struct ka q={0,0,0,0};
    u64 mask=0;
    calls++;
    if (act(sig,0,&q)==0) {
        seen_default=(q.handler==0);
        seen_flags=(q.flags==(SA_RESTORER|SA_RESETHAND|(mode==2?SA_NODEFER:0)));
        seen_restorer=(q.restorer==(u64)restore);
        seen_action_mask=(q.mask==USR2);
    }
    if (sc6(14,2,0,(long)&mask,8,0,0)==0)
        seen_handler_mask=((mask & (USR1|USR2))==(USR1|USR2));
    if (mode==3) {
        if (!seen_default) { msg("[T006-SIGRESET-FAULT-OLD] handler vio disposicion anterior\n"); done(95); }
        if (!seen_flags || !seen_restorer || !seen_action_mask) done(97);
        msg("[T006-SIGRESET-FAULT-HANDLER] default=1 flags=1 restorer=1 mask=1\n"); done(0);
    }
    if (mode==2) {
        if (calls==1) { long self=sc6(39,0,0,0,0,0,0); sc6(62,self,sig,0,0,0,0); done(96); }
        msg("[T006-SIGRESET-NODEFER-OLD] handler reingreso en vez de SIG_DFL\n");
        done(94);
    }
}
static long install(int sig,u64 flags) {
    struct ka a={(u64)handler,flags|SA_RESTORER|SA_RESETHAND,(u64)restore,USR2};
    return act(sig,&a,0);
}
static long wait_child(long child,int *status) {
    long r; do { r=sc6(61,child,(long)status,0,0,0,0); } while(r==-4); return r;
}

static int inspect(void) {
    struct ka old={0,0,0,0}, after={0,0,0,0}; u64 zero=0, oldmask=0, finalmask=~0UL;
    mode=0; calls=seen_default=seen_flags=seen_restorer=seen_action_mask=seen_handler_mask=0;
    CHECK(sc6(14,2,(long)&zero,(long)&oldmask,8,0,0)==0 && act(10,0,&old)==0 && install(10,0)==0,
          51,"[T006-SIGRESET-INSPECT-FAIL] preparar");
    long self=sc6(39,0,0,0,0,0,0);
    CHECK(self>0 && sc6(62,self,10,0,0,0,0)==0 && calls==1,
          51,"[T006-SIGRESET-INSPECT-FAIL] no se ejecuto el handler una vez");
    if (!seen_default) { msg("[T006-SIGRESET-INSPECT-OLD] handler vio disposicion anterior\n"); return 51; }
    CHECK(seen_flags && seen_restorer && seen_action_mask && seen_handler_mask,
          51,"[T006-SIGRESET-INSPECT-FAIL] flags restorer o mascara");
    CHECK(act(10,0,&after)==0 && after.handler==0 &&
          after.flags==(SA_RESTORER|SA_RESETHAND) && after.restorer==(u64)restore && after.mask==USR2 &&
          sc6(14,2,0,(long)&finalmask,8,0,0)==0 && finalmask==0,
          51,"[T006-SIGRESET-INSPECT-FAIL] disposicion o mascara despues del handler");
    CHECK(act(10,&old,0)==0 && sc6(14,2,(long)&oldmask,0,8,0,0)==0,
          51,"[T006-SIGRESET-INSPECT-FAIL] restaurar");
    msg("[T006-SIGRESET-INSPECT-PASS] default_en_handler=1 flags=1 restorer=1 mask=1 restore=1\n"); return 0;
}
static int repeat(void) {
    long child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0,52,"[T006-SIGRESET-REPEAT-FAIL] fork");
    if (child==0) {
        mode=0; calls=0;
        if (install(10,0)!=0) done(90);
        long self=sc6(39,0,0,0,0,0,0);
        if (sc6(62,self,10,0,0,0,0)!=0) done(92);
        sc6(62,self,10,0,0,0,0);
        if (calls==2) msg("[T006-SIGRESET-REPEAT-OLD] segunda entrega capturada\n");
        done(91); /* no debía sobrevivir a la segunda entrega */
    }
    int status=-1;
    CHECK(wait_child(child,&status)==child && status==10,
          52,"[T006-SIGRESET-REPEAT-FAIL] segunda senal no aplico SIG_DFL");
    msg("[T006-SIGRESET-REPEAT-PASS] segunda_termina=1 status_signal=10\n"); return 0;
}
static int nodefer(void) {
    long child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0,53,"[T006-SIGRESET-NODEFER-FAIL] fork");
    if (child==0) {
        mode=2; calls=0;
        if (install(10,SA_NODEFER)!=0) done(90);
        long self=sc6(39,0,0,0,0,0,0);
        sc6(62,self,10,0,0,0,0); done(91);
    }
    int status=-1;
    CHECK(wait_child(child,&status)==child && status==10,
          53,"[T006-SIGRESET-NODEFER-FAIL] default no activo al entrar");
    msg("[T006-SIGRESET-NODEFER-PASS] reentrega_default=1 status_signal=10\n"); return 0;
}
static int fault(void) {
    long child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0,54,"[T006-SIGRESET-FAULT-FAIL] fork");
    if (child==0) {
        mode=3; calls=0;
        if (install(11,0)!=0) done(90);
        __asm__ volatile("movq $1,%%rax\n movq (%%rax),%%rax" ::: "rax","memory");
        done(91);
    }
    int status=-1;
    CHECK(wait_child(child,&status)==child && status==0,
          54,"[T006-SIGRESET-FAULT-FAIL] excepcion no observo SIG_DFL");
    msg("[T006-SIGRESET-FAULT-PASS] sigsegv=1 default_en_handler=1 status=0\n"); return 0;
}
__attribute__((noreturn,used)) void c_start(u64 *sp) {
    const char *arg=sp[0]>1?(const char *)sp[2]:"all"; int r=0;
    if(same(arg,"inspect")) r=inspect();
    else if(same(arg,"repeat")) r=repeat();
    else if(same(arg,"nodefer")) r=nodefer();
    else if(same(arg,"fault")) r=fault();
    else if(same(arg,"all")) {
        if(!(r=inspect()) && !(r=repeat()) && !(r=nodefer()) && !(r=fault()))
            msg("[T006-SIGRESET-PASS] inspect=1 repeat=1 nodefer=1 fault=1\n");
    } else { msg("[T006-SIGRESET-FAIL] argumento desconocido\n"); r=64; }
    done(r);
}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
