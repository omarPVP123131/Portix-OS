/* Imita el stdio de CMake: socketpair(AF_UNIX) + fork + espera con epoll_wait
 * (CMake usa "uv" y espera con epoll). Caso B igual pero con poll().
 * Si el caso A se cuelga y el B no, el defecto está en epoll. */
static long sc(long n,long a,long b,long c,long d,long e,long f){long r;
 register long r10 __asm__("r10")=d; register long r8 __asm__("r8")=e; register long r9 __asm__("r9")=f;
 __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10),"r"(r8),"r"(r9):"rcx","r11","memory");return r;}
#define leer(f,b,n)   sc(0,(long)(f),(long)(b),(long)(n),0,0,0)
#define escribir(f,b,n) sc(1,(long)(f),(long)(b),(long)(n),0,0,0)
#define cerrar(f)     sc(3,(long)(f),0,0,0,0,0)
#define dup2(a,b)     sc(33,(long)(a),(long)(b),0,0,0,0)
#define par(p)        sc(53,1,1,0,(long)(p),0,0)
#define bifurcar()    sc(57,0,0,0,0,0,0)
#define salir(c)      sc(60,(long)(c),0,0,0,0,0)
#define esperar(p,s)  sc(61,(long)(p),(long)(s),0,0,0,0)
#define poll(f,n,t)   sc(7,(long)(f),(long)(n),(long)(t),0,0,0)
#define epoll_crear() sc(291,0,0,0,0,0,0)
#define epoll_ctl(a,o,f,e) sc(233,(long)(a),(long)(o),(long)(f),(long)(e),0,0)
#define epoll_wait(a,ev,mx,t) sc(232,(long)(a),(long)(ev),(long)(mx),(long)(t),0,0)

static unsigned long lon(const char*s){unsigned long n=0;while(s[n])n++;return n;}
static void texto(const char*s){escribir(1,s,lon(s));}
static void num(long v){char b[24];int i=23;int neg=0;b[i--]=0;if(v<0){neg=1;v=-v;}
 if(v==0)b[i--]='0';while(v>0){b[i--]=(char)('0'+v%10);v/=10;}if(neg)b[i--]='-';escribir(1,b+i+1,22-i);}
static void fila(const char*p,long v){texto(p);num(v);texto("\n");}

static void hijo_escribe(long veces){
    static char linea[128];
    long total=0;
    for(long k=0;k<veces;k++){
        int n=0;const char*p="#define __PRUEBA_";
        while(*p)linea[n++]=*p++;
        long v=k;char t[12];int ti=0;
        if(v==0)t[ti++]='0';
        while(v>0){t[ti++]=(char)('0'+v%10);v/=10;}
        while(ti>0)linea[n++]=t[--ti];
        for(int j=0;j<72;j++)linea[n++]=(char)('a'+(k+j)%26);
        linea[n++]='\n';
        long w=escribir(1,linea,n);
        if(w!=n){texto("[HIJO-ERROR] write=");num(w);texto("\n");salir(3);}
        total+=n;
    }
    texto("[HIJO] bytes=");num(total);texto("\n");
    salir(0);
}

struct epoll_event { unsigned int events; unsigned long long data; } __attribute__((packed));
struct pollfd { int fd; short events; short revents; };

static long bucle_epoll(long ep, long fd){
    struct epoll_event ev[4];
    char buf[1024]; long total=0, vueltas=0;
    for(;;){
        long n=epoll_wait(ep, ev, 4, 1000);
        if(n<0){ fila("[EPOLL] epoll_wait=",n); return -1; }
        if(n==0){ vueltas++; if(vueltas>20){ texto("[EPOLL] ATASCO: 20 timeouts sin datos\n"); return -2; } continue; }
        long r=leer(fd,buf,sizeof buf);
        if(r>0) total+=r;
        else if(r==0) break;
        else { fila("[EPOLL] read=",r); return -3; }
    }
    return total;
}

void _start(void){
    int sv[2]; long pid, total;
    /* ── Caso A: epoll_wait ─────────────────────────────────────────── */
    texto("[T-EP] caso A (epoll)\n");
    if(par(sv)!=0){texto("[T-EP] socketpair ERROR\n");salir(1);}
    pid=bifurcar();
    if(pid==0){ cerrar(sv[0]); dup2(sv[1],1); dup2(sv[1],2); cerrar(sv[1]); hijo_escribe(370); }
    cerrar(sv[1]);
    long ep=epoll_crear();
    fila("[T-EP] epfd=",ep);
    if(ep<0){texto("[T-EP] epoll_create1 ERROR\n");salir(1);}
    struct epoll_event reg; reg.events=1; reg.data=0x1234;
    fila("[T-EP] epoll_ctl=",epoll_ctl(ep,1,sv[0],(long)&reg));
    total=bucle_epoll(ep,sv[0]);
    fila("[T-EP] A leidos=",total);
    cerrar(sv[0]); cerrar(ep);
    int st=0; esperar(pid,&st); fila("[T-EP] A estado hijo=",st);

    /* ── Caso B: poll (control) ────────────────────────────────────── */
    texto("[T-EP] caso B (poll)\n");
    if(par(sv)!=0){texto("[T-EP] socketpair ERROR\n");salir(1);}
    pid=bifurcar();
    if(pid==0){ cerrar(sv[0]); dup2(sv[1],1); dup2(sv[1],2); cerrar(sv[1]); hijo_escribe(370); }
    cerrar(sv[1]);
    struct pollfd pf; pf.fd=sv[0]; pf.events=1; pf.revents=0;
    char buf[1024]; long tot2=0, r, v=0;
    for(;;){
        pf.revents=0;
        long n=poll(&pf,1,1000);
        if(n<0){ fila("[T-EP] poll=",n); break; }
        if(n==0){ if(++v>20){ texto("[T-EP] POLL ATASCO\n"); break; } continue; }
        r=leer(sv[0],buf,sizeof buf);
        if(r>0) tot2+=r; else break;
    }
    fila("[T-EP] B leidos=",tot2);
    cerrar(sv[0]);
    int st2=0; esperar(pid,&st2); fila("[T-EP] B estado hijo=",st2);
    texto("[T-EP] fin\n");
    salir(0);
}
