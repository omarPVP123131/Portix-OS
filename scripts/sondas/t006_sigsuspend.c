/* T-006: rt_sigsuspend crudo Linux x86-64, mismo ELF en host y Portix.
 * Comprueba máscara temporal, restauración, despertar y señal ignorada; el
 * caso native usa sólo en Portix su syscall 323. No prueba carreras generales. */
typedef unsigned long u64;
struct action { u64 handler, flags, restorer, mask; };
struct ts { long sec, nsec; };
#define SA_RESTORER 0x04000000UL
#define USR1 (1UL << 9)
#define USR2 (1UL << 11)
#define KILL (1UL << 8)
#define STOP (1UL << 18)
#define HIGH64 (1UL << 63)

static long sc6(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static long native6(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;
    long r; __asm__ volatile("int $0x80":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static void msg(const char *s) { u64 n=0; while(s[n])n++; sc6(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int code) { sc6(60,code,0,0,0,0,0); for (;;) {} }
static int same(const char *a,const char *b) { while(*a && *a==*b){a++;b++;} return *a==*b; }
#define CHECK(c,code,marker) do { if (!(c)) { msg(marker "\n"); return code; } } while (0)
static long mask(int how,const u64 *set,u64 *old) { return sc6(14,how,(long)set,(long)old,8,0,0); }
static long suspend_linux(const u64 *set) { return sc6(130,(long)set,8,0,0,0,0); }
static long wait_child(long pid,int *status) { long r; do {r=sc6(61,pid,(long)status,0,0,0,0);} while(r==-4); return r; }
/* Una CPU permitida: en Linux anfitrión puede no ser la CPU 0. Al heredar la
 * afinidad, el hijo no puede ocultar la ruta del padre cedido en otra CPU. */
static int pin_one_cpu(u64 *saved) {
    u64 one[16]={0};
    if (sc6(204,0,sizeof(one),(long)saved,0,0,0)<8) return 0;
    for (int i=0;i<16;i++) if (saved[i]) {
        one[i]=saved[i] & (~saved[i]+1);
        return sc6(203,0,sizeof(one),(long)one,0,0,0)==0;
    }
    return 0;
}
__attribute__((naked,noinline,used)) static void restore(void) { __asm__ volatile("mov $15,%rax; syscall; ud2"); }
static volatile int seen, alarm_seen;
static volatile u64 seen_mask;
static void handler(int sig) {
    if (sig==14) { alarm_seen++; return; }
    u64 m=0; seen=sig;
    if (mask(2,0,&m)==0) seen_mask=m;
}
static long install(int sig,u64 disp) {
    struct action a={disp,SA_RESTORER,(u64)restore,0};
    return sc6(13,sig,(long)&a,0,8,0,0);
}
static int setup(u64 initial,u64 *old,int ignore_usr2) {
    seen=alarm_seen=0; seen_mask=0;
    return mask(2,&initial,old)==0 && install(10,(u64)handler)==0 &&
           install(12,ignore_usr2?1:(u64)handler)==0 && install(14,(u64)handler)==0;
}
static int sizes(void) {
    u64 saved=0, after=0, temp=USR2;
    CHECK(mask(2,0,&saved)==0,41,"[T006-SIGSUSPEND-SIZE-FAIL] consultar mascara");
    CHECK(sc6(130,(long)&temp,7,0,0,0,0)==-22 &&
          sc6(130,(long)&temp,16,0,0,0,0)==-22 &&
          sc6(130,0,8,0,0,0,0)==-14 && sc6(130,1,8,0,0,0,0)==-14,
          41,"[T006-SIGSUSPEND-SIZE-FAIL] size/efault");
    CHECK(mask(2,0,&after)==0 && after==saved,41,"[T006-SIGSUSPEND-SIZE-FAIL] mascara cambio en error");
    msg("[T006-SIGSUSPEND-SIZE-PASS] size=1 efault=1 sin_efectos=1\n"); return 0;
}
static int pending(int native) {
    u64 saved=0, initial=USR1|USR2|HIGH64, after=0;
    CHECK(setup(initial,&saved,0),42,"[T006-SIGSUSPEND-PENDING-FAIL] setup");
    long self=sc6(39,0,0,0,0,0,0);
    CHECK(self>0 && sc6(62,self,10,0,0,0,0)==0 && seen==0,
          42,"[T006-SIGSUSPEND-PENDING-FAIL] generar pendiente bloqueada");
    u64 temp=USR2|HIGH64|KILL|STOP;
    u64 native_temp=(temp<<1)|(temp>>63);
    long result=native ? native6(323,(long)&native_temp,8,0,0,0,0) : suspend_linux(&temp);
    CHECK(result==-4 && seen==10,42,"[T006-SIGSUSPEND-PENDING-FAIL] EINTR o handler");
    if (seen_mask != (USR1|USR2|HIGH64)) {
        if (!native) msg("[T006-SIGSUSPEND-PENDING-OLD] mascara temporal Linux incorrecta\n");
        else msg("[T006-SIGSUSPEND-NATIVE-FAIL] mascara temporal\n");
        return 42;
    }
    CHECK(mask(2,0,&after)==0 && after==initial && mask(2,&saved,0)==0,
          42,"[T006-SIGSUSPEND-PENDING-FAIL] restaurar mascara");
    if (native) msg("[T006-SIGSUSPEND-NATIVE-PASS] pending=1 mask=1 shadow64=1 restore=1\n");
    else msg("[T006-SIGSUSPEND-PENDING-PASS] pending=1 mask=1 unmaskable=1 shadow64=1 restore=1\n");
    return 0;
}
/* Una señal con acción predeterminada, bloqueada antes pero no durante la
 * espera, debe matar al hijo: restaurar demasiado pronto la volvería a tapar. */
static int fatal_default(void) {
    long child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0,45,"[T006-SIGSUSPEND-DEFAULT-FAIL] fork");
    if (child==0) {
        u64 initial=USR1, temp=0;
        if (install(10,0)!=0 || mask(2,&initial,0)!=0) done(96);
        long self=sc6(39,0,0,0,0,0,0);
        if (self<=0 || sc6(62,self,10,0,0,0,0)!=0) done(96);
        suspend_linux(&temp);
        done(97); /* sigsuspend no debe volver antes de la acción mortal */
    }
    int status=-1; long waited=wait_child(child,&status);
    CHECK(waited==child,45,"[T006-SIGSUSPEND-DEFAULT-FAIL] wait4");
    if (status==(97<<8)) {
        msg("[T006-SIGSUSPEND-DEFAULT-OLD] accion mortal quedo bloqueada\n"); return 45;
    }
    CHECK((status&127)==10,45,"[T006-SIGSUSPEND-DEFAULT-FAIL] estado de senal");
    msg("[T006-SIGSUSPEND-DEFAULT-PASS] senal_temporal_mortal=10\n"); return 0;
}
static int asynchronous(int ignored) {
    /* tmp=0 aísla el despertar: aquí no depende de traducir ningún bit. */
    u64 saved=0,initial=USR1,after=0,temp=0,affinity[16]={0};
    CHECK(setup(initial,&saved,ignored) && pin_one_cpu(affinity),43,"[T006-SIGSUSPEND-WAKE-FAIL] setup/afinidad");
    int sv[2]={-1,-1};
    CHECK(sc6(53,1,1,0,(long)sv,0,0)==0,43,"[T006-SIGSUSPEND-WAKE-FAIL] socketpair");
    long parent=sc6(39,0,0,0,0,0,0), child=sc6(57,0,0,0,0,0,0);
    CHECK(child>=0,43,"[T006-SIGSUSPEND-WAKE-FAIL] fork");
    if (child==0) {
        sc6(3,sv[0],0,0,0,0,0); char c=0;
        if (sc6(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G') done(90);
        struct ts delay={0,200000000};
        if (sc6(35,(long)&delay,0,0,0,0,0)!=0) done(91);
        if (ignored) {
            if (sc6(62,parent,12,0,0,0,0)!=0) done(92);
            if (sc6(35,(long)&delay,0,0,0,0,0)!=0) done(93);
        }
        if (sc6(62,parent,10,0,0,0,0)!=0) done(94);
        c=0; if (sc6(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='A') done(95);
        done(0);
    }
    sc6(3,sv[1],0,0,0,0,0);
    sc6(37,2,0,0,0,0,0); /* vigilante: si no despierta, SIGALRM evita colgar el arnés */
    char c='G'; CHECK(sc6(1,sv[0],(long)&c,1,0,0,0)==1,43,"[T006-SIGSUSPEND-WAKE-FAIL] handshake");
    msg(ignored?"[T006-SIGSUSPEND-IGN-READY] esperando ignorada y capturada\n":"[T006-SIGSUSPEND-WAKE-READY] esperando senal de hijo vivo\n");
    long result=suspend_linux(&temp);
    sc6(37,0,0,0,0,0,0);
    int observed=seen, watchdog=alarm_seen; u64 in_handler=seen_mask;
    c='A'; long ack=sc6(1,sv[0],(long)&c,1,0,0,0);
    int status=-1; long waited=wait_child(child,&status);
    sc6(3,sv[0],0,0,0,0,0);
    CHECK(ack==1 && waited==child && status==0,43,"[T006-SIGSUSPEND-WAKE-FAIL] cierre de hijo");
    CHECK(mask(2,0,&after)==0 && after==initial && mask(2,&saved,0)==0 &&
          sc6(203,0,sizeof(affinity),(long)affinity,0,0,0)==0,
          43,"[T006-SIGSUSPEND-WAKE-FAIL] restauracion mascara/afinidad");
    if (watchdog) {
        msg(ignored?"[T006-SIGSUSPEND-IGN-OLD] despertador de seguridad\n":"[T006-SIGSUSPEND-WAKE-OLD] despertador de seguridad\n");
        return ignored?44:43;
    }
    if (result!=-4 || observed!=10) {
        msg(ignored?"[T006-SIGSUSPEND-IGN-FAIL] interrupcion incorrecta\n":"[T006-SIGSUSPEND-WAKE-FAIL] interrupcion incorrecta\n");
        return ignored?44:43;
    }
    if (in_handler!=USR1) {
        msg(ignored?"[T006-SIGSUSPEND-IGN-FAIL] mascara de handler\n":"[T006-SIGSUSPEND-WAKE-FAIL] mascara de handler\n");
        return ignored?44:43;
    }
    if (ignored) msg("[T006-SIGSUSPEND-IGN-PASS] ignorada_no_interrumpe=1 hijo_vivo=1 handler=1 restore=1\n");
    else msg("[T006-SIGSUSPEND-WAKE-PASS] hijo_vivo=1 despertado_sin_alarma=1 handler=1 restore=1\n");
    return 0;
}
__attribute__((noreturn,used)) void c_start(u64 *sp) {
    const char *arg=sp[0]>1?(const char *)sp[2]:"all"; int r=0;
    if (same(arg,"size")) r=sizes();
    else if (same(arg,"pending")) r=pending(0);
    else if (same(arg,"native")) r=pending(1);
    else if (same(arg,"wake")) r=asynchronous(0);
    else if (same(arg,"ignored")) r=asynchronous(1);
    else if (same(arg,"default")) r=fatal_default();
    else if (same(arg,"all")) {
        if (!(r=sizes()) && !(r=pending(0)) && !(r=asynchronous(0)) && !(r=asynchronous(1)) && !(r=fatal_default()))
            msg("[T006-SIGSUSPEND-PASS] size=1 pending=1 wake=1 ignored=1 default=1\n");
    } else { msg("[T006-SIGSUSPEND-FAIL] argumento desconocido\n"); r=64; }
    done(r);
}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
