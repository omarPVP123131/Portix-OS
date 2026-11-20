/* FIONBIO / O_NONBLOCK en socketpair, sin libc. Los read vacíos se prueban
 * en un hijo con plazo: un kernel que ignore O_NONBLOCK no cuelga la sonda.
 * Comprueba ioctl, F_SETFL/F_GETFL, SOCK_NONBLOCK y propagación tras dup.
 */
static long sc(long n,long a,long b,long c,long d) {
    long r; register long r10 __asm__("r10")=d;
    __asm__ volatile("syscall" : "=a"(r)
        : "a"(n),"D"(a),"S"(b),"d"(c),"r"(r10) : "rcx","r11","memory");
    return r;
}
#define leer(f,b,n)       sc(0,(long)(f),(long)(b),(long)(n),0)
#define escribir(f,b,n)   sc(1,(long)(f),(long)(b),(long)(n),0)
#define cerrar(f)         sc(3,(long)(f),0,0,0)
#define ioctl(f,r,a)      sc(16,(long)(f),(long)(r),(long)(a),0)
#define dup(f)            sc(32,(long)(f),0,0,0)
#define pausa(t)          sc(35,(long)(t),0,0,0)
#define par(t,p)          sc(53,1,(long)(t),0,(long)(p))
#define fork()            sc(57,0,0,0,0)
#define salir(c)          sc(60,(long)(c),0,0,0)
#define esperar(p,s,o)    sc(61,(long)(p),(long)(s),(long)(o),0)
#define matar(p,s)        sc(62,(long)(p),(long)(s),0,0)
#define fcntl(f,c,a)      sc(72,(long)(f),(long)(c),(long)(a),0)
#define F_GETFL 3
#define F_SETFL 4
#define O_NONBLOCK 0x800
#define FIONBIO 0x5421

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
static void fila(const char *s,long n) { texto(s); num(n); texto("\n"); }

struct timespec { long sec; long nsec; };

/* Regresa 0 sólo si leer del extremo vacío devolvió -EAGAIN. */
static int lectura_con_plazo(int fd) {
    long pid=fork();
    if(pid<0) { fila("[T-FIO] fork error=",pid); return 1; }
    if(pid==0) {
        char c; long r=leer(fd,&c,1);
        fila("[T-FIO] read vacio=",r);
        salir(r==-11 ? 0 : 2);
    }
    int st=-1; struct timespec t={0,20000000};
    for(int i=0;i<150;i++) {
        long r=esperar(pid,&st,1); /* WNOHANG */
        if(r==pid) return st==0 ? 0 : 1;
        if(r<0 && r!=-4) { fila("[T-FIO] wait error=",r); return 1; }
        pausa(&t);
    }
    texto("[T-FIO] read bloqueo: timeout\n");
    matar(pid,9);
    esperar(pid,&st,0);
    return 1;
}

static int probar(int modo) {
    int sv[2]; long r; int mal=0, uno=1, cero=0;
    r=par(modo==2 ? (1|O_NONBLOCK) : 1,sv);
    if(r!=0) { fila("[T-FIO] socketpair error=",r); return 1; }
    long fd=sv[0], copia=-1;
    if(modo==0 || modo==3) {
        if(modo==3) {
            copia=dup(fd);
            if(copia<0) { fila("[T-FIO] dup error=",copia); cerrar(sv[0]); cerrar(sv[1]); return 1; }
        }
        r=ioctl(fd,FIONBIO,&uno);
    } else if(modo==1) r=fcntl(fd,F_SETFL,O_NONBLOCK);
    else r=0;
    fila("[T-FIO] activar rc=",r);
    long medido=modo==3 ? copia : fd;
    long flags=fcntl(medido,F_GETFL,0);
    fila("[T-FIO] F_GETFL=",flags);
    if(r!=0 || flags<0 || !(flags&O_NONBLOCK)) mal=1;
    if(lectura_con_plazo((int)medido)) mal=1;
    if(modo==0) {
        r=ioctl(fd,FIONBIO,&cero);
        flags=fcntl(fd,F_GETFL,0);
        fila("[T-FIO] desactivar rc=",r);
        fila("[T-FIO] F_GETFL desactivado=",flags);
        if(r!=0 || flags<0 || (flags&O_NONBLOCK)) mal=1;
    }
    if(copia>=0) cerrar(copia);
    cerrar(sv[0]); cerrar(sv[1]);
    return mal;
}

__attribute__((force_align_arg_pointer, noreturn)) void _start(void) {
    int fallos=0;
    texto("[T-FIO] caso ioctl FIONBIO\n"); fallos+=probar(0);
    texto("[T-FIO] caso fcntl F_SETFL\n"); fallos+=probar(1);
    texto("[T-FIO] caso SOCK_NONBLOCK\n"); fallos+=probar(2);
    texto("[T-FIO] caso dup + FIONBIO\n"); fallos+=probar(3);
    fila("[T-FIO] fallos=",fallos);
    if(fallos) { texto("[T-FIO] FAIL\n"); salir(1); }
    texto("[T-FIO] PASS\n"); salir(0);
    __builtin_unreachable();
}
