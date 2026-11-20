/* clone(2) con memoria privada: CLONE_CHILD_SETTID debe escribir en el hijo,
 * nunca en el padre; CLONE_CHILD_CLEARTID por sí solo no escribe al crear.
 * CLONE_PARENT_SETTID debe escribir sólo en el padre. Cada hijo comprueba su
 * propia copia en la pila; el padre valida su copia y el estado waitpid.
 * Sin libc, para poder comparar exactamente la ABI de Linux y Portix.
 */
static long sc(long n,long a,long b,long c,long d,long e,long f) {
    long r; register long r10 __asm__("r10")=d;
    register long r8 __asm__("r8")=e; register long r9 __asm__("r9")=f;
    __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory");
    return r;
}
#define write(f,b,n) sc(1,(long)(f),(long)(b),(long)(n),0,0,0)
#define clone(f,p,c) sc(56,(long)(f),0,(long)(p),(long)(c),0,0)
#define waitpid(p,s,o) sc(61,(long)(p),(long)(s),(long)(o),0,0,0)
#define kill(p,s) sc(62,(long)(p),(long)(s),0,0,0,0)
#define nanosleep(t) sc(35,(long)(t),0,0,0,0,0)
#define gettid() sc(186,0,0,0,0,0,0)
#define exit(c) sc(60,(long)(c),0,0,0,0,0)
#define PARENT_SETTID 0x00100000UL
#define CHILD_CLEARTID 0x00200000UL
#define CHILD_SETTID 0x01000000UL
#define SIGCHLD 17UL
#define INICIAL (-777)

struct timespec { long sec, nsec; };
static unsigned long len(const char *s) { unsigned long n=0; while(s[n]) n++; return n; }
static void text(const char *s) { write(1,s,len(s)); }
static void number(long v) {
    char b[24]; int i=23,neg=0; b[i--]=0;
    if(v<0) { neg=1; v=-v; } if(!v) b[i--]='0';
    while(v) { b[i--]=(char)('0'+v%10); v/=10; }
    if(neg) b[i--]='-';
    write(1,b+i+1,22-i);
}
static void line(const char *s,long v) { text(s); number(v); text("\n"); }

static volatile int global_ptid, global_ctid;

static int one(unsigned long flags, int global) {
    volatile int parent_tid=INICIAL, child_tid=INICIAL;
    global_ptid=INICIAL; global_ctid=INICIAL;
    volatile int *p=global ? &global_ptid : &parent_tid;
    volatile int *c=global ? &global_ctid : &child_tid;
    long pid=clone(flags|SIGCHLD,p,c);
    if(pid<0) { line("[T-CTID] clone error=",pid); return 1; }
    if(pid==0) {
        long me=gettid(); int observed=*c, observed_parent=*p;
        line("[T-CTID] hijo gettid=",me);
        line("[T-CTID] hijo ctid=",observed);
        line("[T-CTID] hijo ptid=",observed_parent);
        int expected=(flags & CHILD_SETTID) ? (int)me : INICIAL;
        exit(observed==expected && observed_parent==INICIAL ? 0 : 3);
        __builtin_unreachable();
    }
    struct timespec t={0,20000000}; int status=-1, done=0;
    for(int i=0;i<300;i++) {
        long r=waitpid(pid,&status,1); /* WNOHANG: no dejar una espera infinita */
        if(r==pid) { done=1; break; }
        if(r<0 && r!=-4) { line("[T-CTID] wait error=",r); break; }
        nanosleep(&t);
    }
    if(!done) { text("[T-CTID] hijo no terminó: timeout\n"); kill(pid,9); waitpid(pid,&status,0); }
    int vp=*p,vc=*c;
    line("[T-CTID] hijo pid=",pid);
    line("[T-CTID] padre ptid=",vp);
    line("[T-CTID] padre ctid=",vc);
    line("[T-CTID] estado hijo=",status);
    int ok=done && status==0 && vc==INICIAL && vp==((flags&PARENT_SETTID)?(int)pid:INICIAL);
    text(ok ? "[T-CTID] caso PASS\n" : "[T-CTID] caso FAIL\n");
    return !ok;
}

__attribute__((force_align_arg_pointer,noreturn)) void _start(void) {
    int fallos=0;
    text("[T-CTID] caso CHILD_SETTID pila\n"); fallos+=one(CHILD_SETTID,0);
    text("[T-CTID] caso CHILD_CLEARTID sin SETTID pila\n"); fallos+=one(CHILD_CLEARTID,0);
    text("[T-CTID] caso PARENT_SETTID pila\n"); fallos+=one(PARENT_SETTID,0);
    text("[T-CTID] caso PARENT+CHILD+CLEAR pila\n"); fallos+=one(PARENT_SETTID|CHILD_SETTID|CHILD_CLEARTID,0);
    text("[T-CTID] caso CHILD_SETTID BSS/COW\n"); fallos+=one(CHILD_SETTID,1);
    text("[T-CTID] caso PARENT_SETTID BSS/COW\n"); fallos+=one(PARENT_SETTID,1);
    text("[T-CTID] caso PARENT+CHILD+CLEAR BSS/COW\n"); fallos+=one(PARENT_SETTID|CHILD_SETTID|CHILD_CLEARTID,1);
    line("[T-CTID] fallos=",fallos);
    text(fallos ? "[T-CTID] FAIL\n" : "[T-CTID] PASS\n");
    exit(fallos ? 1 : 0); __builtin_unreachable();
}
