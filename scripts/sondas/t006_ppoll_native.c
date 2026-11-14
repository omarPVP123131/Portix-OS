/* T-006: ppoll Portix nativo (int 0x80, nr 170) y referencia Linux raw.
 * El MISMO ELF ejecuta modo native sólo en Portix o linux en ambos sistemas.
 * Linux usa una copia de timespec, como el wrapper nativo de portix-rt (const).
 * La máscara nativa es u64 con señal N en bit N; Linux usa bit N-1. El bit
 * interno 0 sólo refleja la máscara Linux 64, no implementa su entrega.
 * No pretende certificar SMP, carreras o todas las disposiciones de señales. */
typedef unsigned long u64;
struct action {u64 handler,flags,restorer,mask;};
struct ts {long sec,nsec;};
struct pfd {int fd;short events,revents;};
#define RESTORER 0x04000000UL
#define USR1 (1UL<<9)
#define USR2 (1UL<<11)
#define TERM (1UL<<14)
#define RT34 (1UL<<33)
#define KILL (1UL<<8)
#define STOP (1UL<<18)
#define HIGH64 (1UL<<63)
#define CHECK(c,n,m) do {if(!(c)){msg(m "\n");return n;}}while(0)
static int is_native;
static long sc(long n,long a,long b,long c,long d,long e,long f){
    register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;long r;
    __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory");return r;
}
static long native(long n,long a,long b,long c,long d,long e,long f){
    register long r10 __asm__("r10")=d,r8 __asm__("r8")=e,r9 __asm__("r9")=f;long r;
    __asm__ volatile("int $0x80":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory");return r;
}
static void msg(const char *s){u64 n=0;while(s[n])n++;sc(1,1,(long)s,n,0,0,0);}
__attribute__((noreturn))static void done(int n){sc(60,n,0,0,0,0,0);for(;;){}}
static int same(const char *a,const char *b){while(*a && *a==*b){a++;b++;}return *a==*b;}
static u64 to_native(u64 m){return (m<<1)|(m>>63);}
/* Se pasa a ppoll nativo un u64 real, no el u64 Linux ni su dirección. */
static long ppoll_ref(struct pfd *p,u64 n,const struct ts *t,const u64 *m){
    if(is_native){
        u64 temp=0;long ptr=(long)m;
        if(m && (u64)m>=4096){temp=to_native(*m);ptr=(long)&temp;}
        return native(170,(long)p,n,(long)t,ptr,0,0);
    }
    struct ts local={0,0};long tp=(long)t;
    if(t && (u64)t>=4096){local=*t;tp=(long)&local;}
    return sc(271,(long)p,n,tp,(long)m,8,0);
}
static long mask(int how,const u64 *set,u64 *old){return sc(14,how,(long)set,(long)old,8,0,0);}
static long wait_child(long pid,int *status){long r;do{r=sc(61,pid,(long)status,0,0,0,0);}while(r==-4);return r;}
static int pin(u64 *saved){u64 one[16]={0};if(sc(204,0,sizeof(one),(long)saved,0,0,0)<8)return 0;
    for(int i=0;i<16;i++)if(saved[i]){one[i]=saved[i]&(~saved[i]+1);return sc(203,0,sizeof(one),(long)one,0,0,0)==0;}
    return 0;
}
static long now_ns(void){struct ts t={0,0};return sc(228,1,(long)&t,0,0,0,0)==0?t.sec*1000000000L+t.nsec:-1;}
__attribute__((naked,noinline,used))static void restore(void){__asm__ volatile("mov $15,%rax; syscall; ud2");}
static volatile int seen,watchdog;
static volatile u64 during,native_during;
static void handler(int sig){
    if(sig==14){watchdog++;return;}
    u64 m=0,n=0;seen=sig;if(mask(2,0,&m)==0)during=m;
    if(is_native && native(74,2,0,(long)&n,0,0,0)==0)native_during=n;
}
static long action(int sig,u64 disp){struct action a={disp,RESTORER,(u64)restore,0};return sc(13,sig,(long)&a,0,8,0,0);}
static int setup(u64 initial,u64 *saved){
    seen=watchdog=0;during=native_during=0;
    return action(10,(u64)handler)==0 && action(14,(u64)handler)==0 && mask(2,&initial,saved)==0;
}
static int current_is(u64 expected){u64 m=0,n=0;if(mask(2,0,&m)!=0 || m!=expected)return 0;
    return !is_native || (native(74,2,0,(long)&n,0,0,0)==0 && n==to_native(expected));}
static int handler_is(u64 expected){return during==expected && (!is_native || native_during==to_native(expected));}
static int consume_usr1(void){u64 s=USR1;struct ts z={0,0};return sc(128,(long)&s,0,(long)&z,8,0,0)==10;}
static int basic(void){
    struct ts t={0,80000000};long a=now_ns(),r=ppoll_ref(0,0,&t,0),b=now_ns();
    CHECK(r==0 && t.sec==0 && t.nsec==80000000 && a>=0 && b-a>=30000000 && b-a<3000000000L,
          87,"[T006-NPPOLL-BASIC-FAIL] timeout const");
    msg("[T006-NPPOLL-BASIC-PASS] timeout=1 tiempo_const=1\n");return 0;
}
static int efault(void){
    u64 saved=0,initial=USR1|TERM|HIGH64;struct ts t={0,0};
    CHECK(setup(initial,&saved) && current_is(initial),88,"[T006-NPPOLL-EFAULT-FAIL] setup");
    long r=ppoll_ref(0,0,&t,(const u64*)1);
    if(r==0){msg("[T006-NPPOLL-EFAULT-OLD] puntero de mascara ignorado\n");return 88;}
    CHECK(r==-14 && current_is(initial) && mask(2,&saved,0)==0,88,"[T006-NPPOLL-EFAULT-FAIL] efault/restore");
    msg("[T006-NPPOLL-EFAULT-PASS] efault=1 mascara=1\n");return 0;
}
static int pending(void){
    u64 initial=USR1|TERM|HIGH64,saved=0,temp=USR2|HIGH64|KILL|STOP;
    CHECK(setup(initial,&saved) && current_is(initial) && sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)==0,
          89,"[T006-NPPOLL-PENDING-FAIL] setup");
    struct ts t={0,300000000};long r=ppoll_ref(0,0,&t,&temp);
    if(r==0 && !seen){msg("[T006-NPPOLL-PENDING-OLD] pendiente permanecio bloqueada\n");return 89;}
    CHECK(r==-4 && seen==10 && handler_is(USR1|USR2|HIGH64) && current_is(initial) &&
          t.sec==0 && t.nsec==300000000 && mask(2,&saved,0)==0,
          89,"[T006-NPPOLL-PENDING-FAIL] eintr/handler/mascara/const");
    msg("[T006-NPPOLL-PENDING-PASS] eintr=1 temporal=1 shadow64=1 const=1 restore=1\n");return 0;
}
static int errors(void){
    u64 initial=USR1|TERM|HIGH64,saved=0,temp=USR2|HIGH64;struct ts bad={-1,0},z={0,0};
    CHECK(setup(initial,&saved) && sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)==0,
          90,"[T006-NPPOLL-ERROR-FAIL] setup");
    CHECK(ppoll_ref(0,0,&bad,&temp)==-22 && !seen && current_is(initial),90,"[T006-NPPOLL-ERROR-FAIL] timeout/restore");
    CHECK(ppoll_ref((struct pfd*)1,1,&z,&temp)==-14 && !seen && current_is(initial),90,"[T006-NPPOLL-ERROR-FAIL] fds/restore");
    CHECK(consume_usr1() && mask(2,&saved,0)==0,90,"[T006-NPPOLL-ERROR-FAIL] limpieza");
    msg("[T006-NPPOLL-ERROR-PASS] einval=1 efault=1 pendiente=1 restore=1\n");return 0;
}
static int ready(void){
    u64 initial=USR1|HIGH64,saved=0,temp=USR2|HIGH64;int fd[2]={-1,-1};
    CHECK(setup(initial,&saved) && sc(22,(long)fd,0,0,0,0,0)==0,91,"[T006-NPPOLL-READY-FAIL] setup");
    char c='R';CHECK(sc(1,fd[1],(long)&c,1,0,0,0)==1 && sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)==0,
          91,"[T006-NPPOLL-READY-FAIL] datos/senal");
    struct pfd p={fd[0],1,0};struct ts t={1,0};long r=ppoll_ref(&p,1,&t,&temp);
    CHECK(r==1 && (p.revents&1) && !seen && current_is(initial) && t.sec==1 && t.nsec==0,
          91,"[T006-NPPOLL-READY-FAIL] prioridad/restore");
    CHECK(consume_usr1() && mask(2,&saved,0)==0,91,"[T006-NPPOLL-READY-FAIL] limpieza");
    sc(3,fd[0],0,0,0,0,0);sc(3,fd[1],0,0,0,0,0);
    msg("[T006-NPPOLL-READY-PASS] fd_listo=1 pendiente=1 const=1 restore=1\n");return 0;
}
/* kind 0 bloquea la señal sólo en espera; 1 la desbloquea; 2 máscara NULL. */
static int asynchronous(int kind){
    u64 initial=kind==0?TERM|HIGH64:kind==1?USR1|TERM|HIGH64:0;
    u64 temp=kind==0?USR1|USR2|HIGH64:USR2|HIGH64|KILL|STOP,saved=0,affinity[16]={0};
    CHECK(setup(initial,&saved) && pin(affinity),92,"[T006-NPPOLL-ASYNC-FAIL] setup/afinidad");
    int sv[2]={-1,-1};CHECK(sc(53,1,1,0,(long)sv,0,0)==0,92,"[T006-NPPOLL-ASYNC-FAIL] socketpair");
    long parent=sc(39,0,0,0,0,0,0),child=sc(57,0,0,0,0,0,0);CHECK(child>=0,92,"[T006-NPPOLL-ASYNC-FAIL] fork");
    if(child==0){sc(3,sv[0],0,0,0,0,0);char c=0;if(sc(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G')done(95);
        struct ts d={0,200000000};if(sc(35,(long)&d,0,0,0,0,0)!=0 || sc(62,parent,10,0,0,0,0)!=0)done(96);
        if(sc(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='A')done(97);
        done(0);
    }
    sc(3,sv[1],0,0,0,0,0);sc(37,4,0,0,0,0,0);char c='G';
    CHECK(sc(1,sv[0],(long)&c,1,0,0,0)==1,92,"[T006-NPPOLL-ASYNC-FAIL] handshake");
    if(kind==0)msg("[T006-NPPOLL-BLOCK-READY] hijo vivo\n");
    else if(kind==1)msg("[T006-NPPOLL-WAKE-READY] hijo vivo\n");
    else msg("[T006-NPPOLL-NULL-READY] hijo vivo\n");
    struct pfd p={sv[0],1,0};struct ts t={0,700000000};
    long r=ppoll_ref(&p,1,&t,kind==2?0:&temp);int got=seen,alarm_seen=watchdog;u64 in=during,nin=native_during;sc(37,0,0,0,0,0,0);
    c='A';long ack=sc(1,sv[0],(long)&c,1,0,0,0);int status=-1;long w=wait_child(child,&status);sc(3,sv[0],0,0,0,0,0);
    CHECK(ack==1 && w==child && status==0 && !alarm_seen && current_is(initial) &&
          sc(203,0,sizeof(affinity),(long)affinity,0,0,0)==0,92,"[T006-NPPOLL-ASYNC-FAIL] hijo/alarma/restore");
    if(kind==0 && r==-4 && got==10){msg("[T006-NPPOLL-BLOCK-OLD] mascara temporal no bloqueo\n");return 92;}
    if(kind==1 && r==0 && got==0){msg("[T006-NPPOLL-WAKE-OLD] mascara temporal no desbloqueo\n");return 93;}
    u64 expected=kind==0?(USR1|TERM|HIGH64):kind==1?(USR1|USR2|HIGH64):USR1;
    CHECK(r==(kind==0?0:-4) && got==10 && in==expected && (!is_native || nin==to_native(expected)) &&
          t.sec==0 && t.nsec==700000000 && mask(2,&saved,0)==0,92,"[T006-NPPOLL-ASYNC-FAIL] resultado/handler/const");
    if(kind==0)msg("[T006-NPPOLL-BLOCK-PASS] temporal_bloqueo=1 timeout=1 handler_post=1 hijo=0\n");
    else if(kind==1)msg("[T006-NPPOLL-WAKE-PASS] temporal_desbloqueo=1 eintr=1 handler=1 hijo=0\n");
    else msg("[T006-NPPOLL-NULL-PASS] sin_mascara=1 eintr=1 hijo=0\n");
    return 0;
}
static int ignored_rt(void){
    u64 initial=RT34|HIGH64,saved=0,temp=USR2|HIGH64,rt=RT34,affinity[16]={0};struct ts zero={0,0};
    CHECK(setup(initial,&saved) && action(34,1)==0 && pin(affinity),94,"[T006-NPPOLL-RT-FAIL] setup");
    long self=sc(39,0,0,0,0,0,0);
    CHECK(sc(62,self,34,0,0,0,0)==0 && sc(62,self,34,0,0,0,0)==0 &&
          sc(128,(long)&rt,0,(long)&zero,8,0,0)==34 && sc(128,(long)&rt,0,(long)&zero,8,0,0)==34 &&
          sc(128,(long)&rt,0,(long)&zero,8,0,0)==-11,94,"[T006-NPPOLL-RT-FAIL] bloqueada/sigtimedwait");
    msg("[T006-NPPOLL-RT-BLOCKED-PASS] sigtimedwait=2 cola_vacia=1\n");
    int sv[2];CHECK(sc(53,1,1,0,(long)sv,0,0)==0,94,"[T006-NPPOLL-RT-FAIL] socketpair");
    long child=sc(57,0,0,0,0,0,0);CHECK(child>=0,94,"[T006-NPPOLL-RT-FAIL] fork");
    if(child==0){sc(3,sv[0],0,0,0,0,0);char c=0;if(sc(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='G')done(95);
        struct ts d={0,200000000};if(sc(35,(long)&d,0,0,0,0,0)!=0)done(96);
        int failed=0;for(int i=0;i<40;i++)if(sc(62,self,34,0,0,0,0)!=0)failed++;
        c='X';if(sc(1,sv[1],(long)&c,1,0,0,0)!=1)done(97);
        c=0;if(sc(0,sv[1],(long)&c,1,0,0,0)!=1 || c!='A')done(98);done(failed?91:0);}
    sc(3,sv[1],0,0,0,0,0);sc(37,4,0,0,0,0,0);char c='G';
    CHECK(sc(1,sv[0],(long)&c,1,0,0,0)==1,94,"[T006-NPPOLL-RT-FAIL] handshake");
    msg("[T006-NPPOLL-RT-READY] RT ignoradas del hijo\n");
    struct pfd p={sv[0],1,0};struct ts t={1,0};long r=ppoll_ref(&p,1,&t,&temp);sc(37,0,0,0,0,0,0);
    c=0;long got=sc(0,sv[0],(long)&c,1,0,0,0);int byte_ok=got==1 && c=='X';c='A';long ack=sc(1,sv[0],(long)&c,1,0,0,0);
    int status=-1;long w=wait_child(child,&status);sc(3,sv[0],0,0,0,0,0);
    CHECK(r==1 && (p.revents&1) && byte_ok && ack==1 && w==child && !watchdog && current_is(initial) &&
          t.sec==1 && t.nsec==0 && sc(203,0,sizeof(affinity),(long)affinity,0,0,0)==0,94,"[T006-NPPOLL-RT-FAIL] readiness/restore");
    if(status==(91<<8)){msg("[T006-NPPOLL-RT-OLD] RT bloqueadas agotaron cola\n");return 94;}
    CHECK(status==0 && sc(128,(long)&rt,0,(long)&zero,8,0,0)==-11 && mask(2,&saved,0)==0,
          94,"[T006-NPPOLL-RT-FAIL] cola o hijo");
    msg("[T006-NPPOLL-RT-PASS] envios=40 no_eintr=1 hijo=0 cola_vacia=1 restore=1\n");return 0;
}
static int fatal(void){
    long child=sc(57,0,0,0,0,0,0);CHECK(child>=0,95,"[T006-NPPOLL-FATAL-FAIL] fork");
    if(child==0){u64 blocked=USR1,temp=0;if(action(10,0)!=0 || mask(2,&blocked,0)!=0)done(96);
        if(sc(62,sc(39,0,0,0,0,0,0),10,0,0,0,0)!=0)done(97);
        struct ts t={0,300000000};long r=ppoll_ref(0,0,&t,&temp);done(r==0?91:98);}
    int status=-1;long w=wait_child(child,&status);CHECK(w==child,95,"[T006-NPPOLL-FATAL-FAIL] wait");
    if(status==(91<<8)){msg("[T006-NPPOLL-FATAL-OLD] accion mortal quedo bloqueada\n");return 95;}
    CHECK((status&127)==10,95,"[T006-NPPOLL-FATAL-FAIL] accion predeterminada");
    msg("[T006-NPPOLL-FATAL-PASS] senal_mortal=10 hijo=1\n");return 0;
}
__attribute__((noreturn,used))void c_start(u64 *sp){
    const char *dialect=sp[0]>1?(const char*)sp[2]:"native";
    const char *a=sp[0]>2?(const char*)sp[3]:"all";
    if(same(dialect,"native"))is_native=1;else if(same(dialect,"linux"))is_native=0;else done(64);
    int r=0;
    if(same(a,"basic"))r=basic();else if(same(a,"efault"))r=efault();else if(same(a,"pending"))r=pending();
    else if(same(a,"errors"))r=errors();else if(same(a,"ready"))r=ready();else if(same(a,"block"))r=asynchronous(0);
    else if(same(a,"wake"))r=asynchronous(1);else if(same(a,"null"))r=asynchronous(2);else if(same(a,"rt"))r=ignored_rt();
    else if(same(a,"fatal"))r=fatal();
    else if(same(a,"all")){
        if(!(r=basic()) && !(r=efault()) && !(r=pending()) && !(r=errors()) && !(r=ready()) &&
           !(r=asynchronous(0)) && !(r=asynchronous(1)) && !(r=asynchronous(2)) && !(r=ignored_rt()) && !(r=fatal()))
            msg("[T006-NPPOLL-PASS] basic=1 efault=1 pending=1 errors=1 ready=1 block=1 wake=1 null=1 rt=1 fatal=1\n");
    }else {msg("[T006-NPPOLL-FAIL] argumento\n");r=64;}done(r);
}
__asm__(".global _start\n_start:\n mov %rsp,%rdi\n andq $-16,%rsp\n call c_start\n ud2\n");
