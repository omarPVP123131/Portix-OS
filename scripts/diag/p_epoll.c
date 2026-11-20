/* Prueba de socketpair + fork con los dos bucles que usan programas como
 * CMake/libuv: epoll_wait y poll. No usa libc. Cada caso debe transmitir los
 * 34.319 bytes esperados, recibir EOF y recoger al hijo con estado 0. Un
 * timeout, error, transmisión incompleta o hijo fallido termina con código 1;
 * regresar al prompt de la consola por sí solo NO significa que pase.
 *
 * gcc -O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie \
 *     -o scripts/diag/p_epoll scripts/diag/p_epoll.c
 */
static long sc(long n, long a, long b, long c, long d, long e, long f) {
    long r;
    register long r10 __asm__("r10") = d;
    register long r8 __asm__("r8") = e;
    register long r9 __asm__("r9") = f;
    __asm__ volatile("syscall" : "=a"(r)
                     : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9)
                     : "rcx", "r11", "memory");
    return r;
}
#define leer(f,b,n)       sc(0,(long)(f),(long)(b),(long)(n),0,0,0)
#define escribir(f,b,n)   sc(1,(long)(f),(long)(b),(long)(n),0,0,0)
#define cerrar(f)         sc(3,(long)(f),0,0,0,0,0)
#define dup2(a,b)         sc(33,(long)(a),(long)(b),0,0,0,0)
#define par(p)            sc(53,1,1,0,(long)(p),0,0)
#define bifurcar()        sc(57,0,0,0,0,0,0)
#define salir(c)          sc(60,(long)(c),0,0,0,0,0)
#define esperar(p,s)      sc(61,(long)(p),(long)(s),0,0,0,0)
#define poll(f,n,t)       sc(7,(long)(f),(long)(n),(long)(t),0,0,0)
#define epoll_crear()     sc(291,0,0,0,0,0,0)
#define epoll_ctl(a,o,f,e) sc(233,(long)(a),(long)(o),(long)(f),(long)(e),0,0)
#define epoll_wait(a,e,m,t) sc(232,(long)(a),(long)(e),(long)(m),(long)(t),0,0)

static unsigned long lon(const char *s) { unsigned long n=0; while(s[n]) n++; return n; }
static void texto(const char *s) { escribir(1,s,lon(s)); }
static void num(long v) {
    char b[24]; int i=23, neg=0; b[i--]=0;
    if(v<0) { neg=1; v=-v; }
    if(v==0) b[i--]='0';
    while(v>0) { b[i--]=(char)('0'+v%10); v/=10; }
    if(neg) b[i--]='-';
    escribir(1,b+i+1,22-i);
}
static void fila(const char *s, long n) { texto(s); num(n); texto("\n"); }

static void hijo_escribe(void) {
    char linea[128]; long total=0;
    for(long k=0;k<370;k++) {
        int n=0; const char *p="#define __PRUEBA_";
        while(*p) linea[n++]=*p++;
        long v=k; char t[12]; int ti=0;
        if(v==0) t[ti++]='0';
        while(v>0) { t[ti++]=(char)('0'+v%10); v/=10; }
        while(ti>0) linea[n++]=t[--ti];
        for(int j=0;j<72;j++) linea[n++]=(char)('a'+(k+j)%26);
        linea[n++]='\n';
        if(escribir(1,linea,n)!=n) salir(3);
        total+=n;
    }
    texto("[HIJO] bytes="); num(total); texto("\n");
    salir(0);
}

struct epoll_event { unsigned int events; unsigned long long data; } __attribute__((packed));
struct pollfd { int fd; short events; short revents; };

/* Devuelve -1 por error, -2 por timeout y otro negativo por lectura fallida. */
static long bucle_lectura(int usar_epoll, int fd) {
    struct epoll_event ev[4]; struct pollfd pf;
    char buf[1024]; long total=0, vacios=0, ep=-1;
    if(usar_epoll) {
        ep=epoll_crear();
        fila("[T-EP] epfd=",ep);
        if(ep<0) return -1;
        struct epoll_event reg; reg.events=1; reg.data=0x1234;
        long r=epoll_ctl(ep,1,fd,&reg);
        fila("[T-EP] epoll_ctl=",r);
        if(r!=0) { cerrar(ep); return -1; }
    } else {
        pf.fd=fd; pf.events=1; pf.revents=0;
    }
    for(;;) {
        long n;
        if(usar_epoll) n=epoll_wait(ep,ev,4,1000);
        else { pf.revents=0; n=poll(&pf,1,1000); }
        if(n==-4) continue; /* EINTR: intentar otra vez. */
        if(n<0) { fila("[T-EP] espera error=",n); total=-1; break; }
        if(n==0) {
            if(++vacios>20) { texto("[T-EP] ERROR: timeout\n"); total=-2; break; }
            continue;
        }
        vacios=0;
        long r=leer(fd,buf,sizeof buf);
        if(r==-4) continue;
        if(r>0) total+=r;
        else if(r==0) break; /* EOF del extremo remoto. */
        else { fila("[T-EP] read error=",r); total=-3; break; }
    }
    if(ep>=0) cerrar(ep);
    return total;
}

static int caso(int usar_epoll) {
    int sv[2], st=-1;
    long r=par(sv);
    if(r!=0) { fila("[T-EP] socketpair error=",r); return 1; }
    long pid=bifurcar();
    if(pid<0) { fila("[T-EP] fork error=",pid); cerrar(sv[0]); cerrar(sv[1]); return 1; }
    if(pid==0) {
        cerrar(sv[0]);
        if(dup2(sv[1],1)!=1 || dup2(sv[1],2)!=2) salir(4);
        if(sv[1]!=1 && sv[1]!=2) cerrar(sv[1]);
        hijo_escribe();
    }
    cerrar(sv[1]);
    long total=bucle_lectura(usar_epoll,sv[0]);
    cerrar(sv[0]);
    long esperado=esperar(pid,&st);
    fila(usar_epoll ? "[T-EP] A leidos=" : "[T-EP] B leidos=",total);
    fila(usar_epoll ? "[T-EP] A estado hijo=" : "[T-EP] B estado hijo=",st);
    fila(usar_epoll ? "[T-EP] A waitpid=" : "[T-EP] B waitpid=",esperado);
    int ok=(total==34319 && esperado==pid && st==0);
    texto(usar_epoll ? (ok ? "[T-EP] A PASS\n" : "[T-EP] A FAIL\n")
                     : (ok ? "[T-EP] B PASS\n" : "[T-EP] B FAIL\n"));
    return !ok;
}

void _start(void) {
    texto("[T-EP] caso A (epoll)\n");
    int a=caso(1);
    texto("[T-EP] caso B (poll)\n");
    int b=caso(0);
    if(a || b) { texto("[T-EP] FAIL\n"); salir(1); }
    texto("[T-EP] PASS\n");
    salir(0);
}
