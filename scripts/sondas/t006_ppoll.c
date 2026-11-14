/* ppoll Linux x86-64: mismo ELF estático en Linux y Portix.
 * Pruebas dirigidas de fds, timeout raw, máscaras y señales. No certifican SMP. */
typedef unsigned long u64;
struct action { u64 handler, flags, restorer, mask; };
struct ts { long sec, nsec; };
struct pfd { int fd; short events, revents; };
#define RESTORER 0x04000000UL
#define USR1 (1UL<<9)
#define USR2 (1UL<<11)
#define TERM (1UL<<14)
#define KILL (1UL<<8)
#define STOP (1UL<<18)
#define HIGH64 (1UL<<63)
#define IN 1
#define OUT 4
#define NVAL 32
static long sc(long n,long a,long b,long c,long d,long e,long f) {
    register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;
    long r; __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory"); return r;
}
static void msg(const char *s) { u64 n=0; while(s[n])n++; sc(1,1,(long)s,n,0,0,0); }
__attribute__((noreturn)) static void done(int c) { sc(60,c,0,0,0,0,0); for(;;){} }
static int same(const char *a,const char *b) { while(*a && *a==*b) {a++;b++;} return *a==*b; }
#define CHECK(c,n,m) do { if (!(c)) {msg(m "\n");return n;} } while(0)
__attribute__((naked,noinline,used)) static void restore(void) { __asm__ volatile("mov $15,%rax; syscall; ud2"); }
static volatile int seen,watchdog;
static volatile u64 during;
static void handler(int sig) {
    if(sig==14) {watchdog++;return;}
    u64 m=0; if(sc(14,2,0,(long)&m,8,0,0)==0) during=m; seen=sig;
}
static long action(int sig,u64 disp) {struct action a={disp,RESTORER,(u64)restore,0};return sc(13,sig,(long)&a,0,8,0,0);}
static long mask(int how,const u64 *set,u64 *old) {return sc(14,how,(long)set,(long)old,8,0,0);}
static long ppoll(struct pfd *p,u64 n,struct ts *t,const u64 *m,u64 size) {return sc(271,(long)p,(long)n,(long)t,(long)m,size,0);}
static long now_ns(void) {struct ts t={0,0};return sc(228,1,(long)&t,0,0,0,0)==0?t.sec*1000000000L+t.nsec:-1;}
static long wait_child(long pid,int *status) {long r;do {r=sc(61,pid,(long)status,0,0,0,0);} while(r==-4);return r;}
static int pin(u64 *saved) {u64 one[16]={0};if(sc(204,0,sizeof(one),(long)saved,0,0,0)<8)return 0;for(int i=0;i<16;i++)if(saved[i]){one[i]=saved[i]&(~saved[i]+1);return sc(203,0,sizeof(one),(long)one,0,0,0)==0;}return 0;}
static int init_signal(u64 initial,u64 *saved,int ignore2) {
    seen=watchdog=0;during=0;
    return action(10,(u64)handler)==0 && action(12,ignore2?1:(u64)handler)==0 &&
           action(14,(u64)handler)==0 && mask(2,&initial,saved)==0;
}
static int basic(void) {
    int fd[2]={-1,-1}; CHECK(sc(22,(long)fd,0,0,0,0,0)==0,70,"[T006-PPOLL-BASIC-FAIL] pipe");
    struct pfd p={fd[0],IN,123};struct ts z={0,0};
    CHECK(ppoll(&p,1,&z,0,0)==0 && p.revents==0,70,"[T006-PPOLL-BASIC-FAIL] pipe vacio");
    char b='P';CHECK(sc(1,fd[1],(long)&b,1,0,0,0)==1,70,"[T006-PPOLL-BASIC-FAIL] write");
    struct pfd arr[4]={{fd[0],IN,0},{fd[1],OUT,0},{-1,IN,123},{12345,IN,0}};z.sec=z.nsec=0;
    CHECK(ppoll(arr,4,&z,0,0)==3 && (arr[0].revents&IN) && (arr[1].revents&OUT) &&
          arr[2].revents==0 && arr[3].revents==NVAL,70,"[T006-PPOLL-BASIC-FAIL] readiness/nval");
    b=0;CHECK(sc(0,fd[0],(long)&b,1,0,0,0)==1 && b=='P',70,"[T006-PPOLL-BASIC-FAIL] read");
    sc(3,fd[0],0,0,0,0,0);sc(3,fd[1],0,0,0,0,0);
    u64 m=0;z.sec=z.nsec=0;
    CHECK(ppoll(0,0,&z,&m,7)==-22 && ppoll(0,0,&z,(void*)1,8)==-14 &&
          ppoll((void*)1,1,&z,0,0)==-14 && ppoll(0,0,&z,0,7)==0,
          70,"[T006-PPOLL-BASIC-FAIL] size/efault");
    z.sec=-1;z.nsec=0;CHECK(ppoll(0,0,&z,0,8)==-22,70,"[T006-PPOLL-BASIC-FAIL] negativo");
    z.sec=0;z.nsec=1000000000;CHECK(ppoll(0,0,&z,0,8)==-22,70,"[T006-PPOLL-BASIC-FAIL] nanosegundos");
    msg("[T006-PPOLL-BASIC-PASS] fds=1 nval=1 size=1 efault=1 timespec=1\n");return 0;
}
static int timeout_case(void) {
    struct ts t={0,80000000};long start=now_ns();long r=ppoll(0,0,&t,0,0);long end=now_ns();
    CHECK(r==0 && start>=0 && end-start>=30000000L && end-start<3000000000L,
          71,"[T006-PPOLL-TIME-FAIL] espera");
    if(t.sec==0 && t.nsec==80000000L) {msg("[T006-PPOLL-TIME-OLD] timeout raw no actualizado\n");return 71;}
    CHECK(t.sec==0 && t.nsec==0,71,"[T006-PPOLL-TIME-FAIL] restante");
    msg("[T006-PPOLL-TIME-PASS] timeout_real=1 raw_cero=1\n");return 0;
}
static int blocked(void) {
    u64 initial=USR1|TERM|HIGH64,saved=0,after=0,temp=USR1|HIGH64|KILL|STOP;
    CHECK(init_signal(initial,&saved,0) && sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)==0,
          75,"[T006-PPOLL-BLOCK-FAIL] setup");
    struct ts t={0,80000000};long r=ppoll(0,0,&t,&temp,8);
    CHECK(r==0 && seen==0 && mask(2,0,&after)==0 && after==initial,
          75,"[T006-PPOLL-BLOCK-FAIL] mascara temporal o restore");
    /* No desbloquear la pendiente al terminar este caso; cada ejecución es un proceso. */
    msg("[T006-PPOLL-BLOCK-PASS] temporal_usr1=1 sombra64=1 restore=1\n");return 0;
}
static int pending(void) {
    u64 initial=USR1|TERM|HIGH64,saved=0,after=0,temp=USR2|HIGH64|KILL|STOP;
    CHECK(init_signal(initial,&saved,0) && sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)==0,
          72,"[T006-PPOLL-PENDING-FAIL] setup");
    struct ts t={0,300000000};long r=ppoll(0,0,&t,&temp,8);
    if(r==0 && seen==0) {msg("[T006-PPOLL-PENDING-OLD] espera ignoro pendiente\n");return 72;}
    CHECK(r==-4 && seen==10 && during==(USR1|USR2|HIGH64) && mask(2,0,&after)==0 && after==initial,
          72,"[T006-PPOLL-PENDING-FAIL] eintr/handler/mascara/restore");
    CHECK(t.sec==0 && t.nsec>0 && t.nsec<=300000000,72,"[T006-PPOLL-PENDING-FAIL] restante");
    CHECK(mask(2,&saved,0)==0,72,"[T006-PPOLL-PENDING-FAIL] mascara final");
    msg("[T006-PPOLL-PENDING-PASS] eintr=1 temporal=1 shadow64=1 restore=1\n");return 0;
}
static int ready_pending(void) {
    u64 initial=USR1,saved=0,after=0,temp=0;
    CHECK(init_signal(initial,&saved,0),76,"[T006-PPOLL-READY-FAIL] setup");
    int fd[2];CHECK(sc(22,(long)fd,0,0,0,0,0)==0,76,"[T006-PPOLL-READY-FAIL] pipe");
    char b='R';CHECK(sc(1,fd[1],(long)&b,1,0,0,0)==1 &&
          sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)==0,76,"[T006-PPOLL-READY-FAIL] datos/senal");
    struct pfd p={fd[0],IN,0};struct ts t={1,0};long r=ppoll(&p,1,&t,&temp,8);
    CHECK(r==1 && (p.revents&IN) && seen==0 && mask(2,0,&after)==0 && after==initial,
          76,"[T006-PPOLL-READY-FAIL] prioridad o restore");
    sc(3,fd[0],0,0,0,0,0);sc(3,fd[1],0,0,0,0,0);
    msg("[T006-PPOLL-READY-PASS] fd_listo=1 pendiente_sigue_bloqueada=1 restore=1\n");return 0;
}
/* kind 0: ppoll máscara NULL; 1: ignorada y byte real; 2: ppoll nfds=0
 * infinito; 3: poll nfds=0 infinito; 4: poll fd y señal capturada. */
static int asynchronous(int kind) {
    u64 affinity[16]={0}, saved=0,initial=0,temp=0,after=0;
    CHECK(init_signal(initial,&saved,kind==1) && pin(affinity),77,"[T006-PPOLL-ASYNC-FAIL] setup/afinidad");
    int sv[2]={-1,-1};CHECK(sc(53,1,1,0,(long)sv,0,0)==0,77,"[T006-PPOLL-ASYNC-FAIL] socketpair");
    long parent=sc(39,0,0,0,0,0,0),child=sc(57,0,0,0,0,0,0);CHECK(child>=0,77,"[T006-PPOLL-ASYNC-FAIL] fork");
    if(child==0) {
        sc(3,sv[0],0,0,0,0,0);char c=0;
        if(sc(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G')done(90);
        struct ts delay={0,200000000};if(sc(35,(long)&delay,0,0,0,0,0)!=0)done(91);
        if(sc(62,parent,kind==1?12:10,0,0,0,0)!=0)done(92);
        if(kind==1){delay.nsec=100000000;if(sc(35,(long)&delay,0,0,0,0,0)!=0)done(93);c='X';if(sc(1,sv[1],(long)&c,1,0,0,0)!=1)done(94);}
        c=0;if(sc(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='A')done(95);done(0);
    }
    sc(3,sv[1],0,0,0,0,0);sc(37,4,0,0,0,0,0);char c='G';
    CHECK(sc(1,sv[0],(long)&c,1,0,0,0)==1,77,"[T006-PPOLL-ASYNC-FAIL] handshake");
    if(kind==0)msg("[T006-PPOLL-NOMASK-READY] esperando señal del hijo\n");
    else if(kind==1)msg("[T006-PPOLL-IGN-READY] esperando señal ignorada y byte\n");
    else if(kind==2)msg("[T006-PPOLL-INFINITE-READY] esperando señal con nfds cero\n");
    else if(kind==3)msg("[T006-POLL-ZERO-READY] esperando señal con nfds cero\n");
    else msg("[T006-POLL-FD-READY] esperando señal y fd\n");
    struct pfd p={sv[0],IN,0};struct ts t={1,0};
    long r=kind==2?ppoll(0,0,0,&temp,8):kind==3?sc(7,0,0,-1,0,0,0):
           kind==4?sc(7,(long)&p,1,1000,0,0,0):ppoll(&p,1,&t,kind==0?0:&temp,8);
    int got=seen, alarm_seen=watchdog;sc(37,0,0,0,0,0,0);
    if(kind==1 && r==1){c=0;if(sc(0,sv[0],(long)&c,1,0,0,0)!=1 || c!='X')r=-99;}
    c='A';long ack=sc(1,sv[0],(long)&c,1,0,0,0);int status=-1;long w=wait_child(child,&status);sc(3,sv[0],0,0,0,0,0);
    CHECK(ack==1 && w==child && status==0 && !alarm_seen && mask(2,0,&after)==0 && after==initial &&
          mask(2,&saved,0)==0 && sc(203,0,sizeof(affinity),(long)affinity,0,0,0)==0,
          77,"[T006-PPOLL-ASYNC-FAIL] hijo/alarma/restore");
    if(kind==0 && r==0 && got==10){msg("[T006-PPOLL-NOMASK-OLD] poll no interrumpio\n");return 73;}
    if(kind==2 && r==0){msg("[T006-PPOLL-INFINITE-OLD] espera infinita retorno en el acto\n");return 74;}
    if(kind==3 && r==0){msg("[T006-POLL-ZERO-OLD] espera infinita retorno en el acto\n");return 79;}
    if(kind==4 && r==0 && got==10){msg("[T006-POLL-FD-OLD] espera no interrumpio\n");return 80;}
    if(kind==1){CHECK(r==1 && got==0,77,"[T006-PPOLL-IGN-FAIL] ignorada interrumpio o byte ausente");msg("[T006-PPOLL-IGN-PASS] no_eintr=1 byte_real=1 hijo=0\n");}
    else if(kind==0){CHECK(r==-4 && got==10,77,"[T006-PPOLL-NOMASK-FAIL] eintr/handler");msg("[T006-PPOLL-NOMASK-PASS] eintr=1 handler=1 hijo=0\n");}
    else if(kind==2){CHECK(r==-4 && got==10,77,"[T006-PPOLL-INFINITE-FAIL] eintr/handler");msg("[T006-PPOLL-INFINITE-PASS] nfds0=1 timeout_null=1 eintr=1 hijo=0\n");}
    else if(kind==3){CHECK(r==-4 && got==10,77,"[T006-POLL-ZERO-FAIL] eintr/handler");msg("[T006-POLL-ZERO-PASS] nfds0=1 timeout_infinito=1 eintr=1 hijo=0\n");}
    else {CHECK(r==-4 && got==10,77,"[T006-POLL-FD-FAIL] eintr/handler");msg("[T006-POLL-FD-PASS] fd=1 eintr=1 hijo=0\n");}
    return 0;
}
__attribute__((noreturn,used)) void c_start(u64 *sp) {
    const char *arg=sp[0]>1?(const char*)sp[2]:"all";int r=0;
    if(same(arg,"basic"))r=basic();else if(same(arg,"time"))r=timeout_case();else if(same(arg,"blocked"))r=blocked();
    else if(same(arg,"pending"))r=pending();else if(same(arg,"ready"))r=ready_pending();
    else if(same(arg,"nomask"))r=asynchronous(0);else if(same(arg,"ignored"))r=asynchronous(1);else if(same(arg,"infinite"))r=asynchronous(2);
    else if(same(arg,"pollzero"))r=asynchronous(3);else if(same(arg,"pollfd"))r=asynchronous(4);
    else if(same(arg,"all")) {
        /* blocked/ready dejan una señal pendiente bloqueada y van separados. */
        if(!(r=basic()) && !(r=timeout_case()) && !(r=pending()) && !(r=asynchronous(0)) && !(r=asynchronous(1)) && !(r=asynchronous(2)) && !(r=asynchronous(3)) && !(r=asynchronous(4)))
            msg("[T006-PPOLL-PASS] basic=1 time=1 pending=1 nomask=1 ignored=1 infinite=1 pollzero=1 pollfd=1\n");
    } else {msg("[T006-PPOLL-FAIL] argumento\n");r=78;}done(r);
}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
