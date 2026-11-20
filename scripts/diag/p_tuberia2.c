/* Tuberias en Ring 3, sin libc. Caso 1: escritor a 36690 B y lector que lee;
 * caso 2: lector en O_NONBLOCK (comprueba que el escritor NO hereda EAGAIN). */
typedef unsigned long u64;
static long sc3(long n, long a, long b, long c) {
    long r;
    __asm__ volatile("syscall" : "=a"(r) : "a"(n), "D"(a), "S"(b), "d"(c) : "rcx", "r11", "memory");
    return r;
}
#define leer(f,b,n)     sc3(0,(long)(f),(long)(b),(long)(n))
#define escribir(f,b,n) sc3(1,(long)(f),(long)(b),(long)(n))
#define abrir(r,f,m)    sc3(2,(long)(r),(long)(f),(long)(m))
#define cerrar(f)       sc3(3,(long)(f),0,0)
#define tuberia(p)      sc3(22,(long)(p),0,0)
#define fcntl(f,c,a)    sc3(72,(long)(f),(long)(c),(long)(a))
#define bifurcar()      sc3(57,0,0,0)
#define salir(c)        sc3(60,(long)(c),0,0)
#define esperar(p,s)    sc3(61,(long)(p),(long)(s),0)
#define O_WRONLY 1
#define O_CREAT  0100
#define O_TRUNC  01000
#define F_SETFL  4
#define O_NONBLOCK 04000

static unsigned long lon(const char *s){unsigned long n=0;while(s[n])n++;return n;}
static void texto(const char *s){escribir(1,s,lon(s));}
static void num(long v){char b[24];int i=23;int negativo=0;b[i--]=0;
 if(v<0){negativo=1;v=-v;}
 if(v==0)b[i--]='0';
 while(v>0){b[i--]=(char)('0'+v%10);v/=10;}
 if(negativo)b[i--]='-';
 escribir(1,b+i+1,22-i);}
static void fila(const char *p,long v){texto(p);num(v);texto("\n");}
static char const *ESTADO;

/* El hijo: escribe `veces` bloques de 128 B. `destino` ya es su stdout. */
static void generador(long veces){
    static char linea[128];
    long total=0;
    for(long k=0;k<veces;k++){
        int n=0;const char *p="#define __PRUEBA_";
        while(*p)linea[n++]=*p++;
        long v=k;char t[12];int ti=0;
        if(v==0)t[ti++]='0';
        while(v>0){t[ti++]=(char)('0'+v%10);v/=10;}
        while(ti>0)linea[n++]=t[--ti];
        linea[n++]=' ';
        for(int j=0;j<70;j++)linea[n++]=(char)('a'+(k+j)%26);
        linea[n++]='\n';
        long w;
        while((w=escribir(1,linea,n))<0){
            /* EAGAIN (-11): la tuberia esta llena y el escritor es no bloqueante */
            texto("[GEN-EAGAIN]\n");
            salir(7);
        }
        if(w!=n){texto("[GEN-ERROR] write=");num(w);texto("\n");salir(3);}
        total+=n;
    }
    texto("[GEN] bytes escritos=");num(total);texto("\n");
    salir(0);
}

/* Lector: consume hasta EOF. Devuelve bytes leidos; guarda el ultimo retorno. */
static long ultimo_retorno;
static long lector(long fd, long pausas){
    char buf[1024]; /* pila, no .bss: descarta problemas de mapeo del BSS */
    long total=0,r,vuelta=0;
    while((r=leer(fd,buf,sizeof buf))>0){total+=r;
        if(pausas>0&&++vuelta<pausas){for(volatile int i=0;i<200000;i++){ /* lento */ }}}
    ultimo_retorno=r;
    return total;
}

static void preparar(char *ruta,const char *sufijo){
    int i=0;const char *p="/root/t";
    while(*p)ruta[i++]=*p++;
    while(*sufijo)ruta[i++]=*sufijo++;
    ruta[i]=0;
}

void _start(void){
    static char ruta[64];
    int fds[2];
    texto("[T-PIPE] inicio\n");

    /* ── Caso 1: tuberia anonima, lectura bloqueante (lo normal) ───────── */
    if(tuberia(fds)!=0){texto("[T-PIPE] pipe ERROR\n");salir(1);}
    preparar(ruta,"1");
    long pid=bifurcar();
    if(pid==0){
        cerrar(fds[0]);
        /* stdout del hijo -> extremo de escritura de la tuberia */
        sc3(33,fds[1],1,0); sc3(33,fds[1],2,0); cerrar(fds[1]);
        generador(400);
    }
    cerrar(fds[1]);
    long n1=lector(fds[0],0);
    cerrar(fds[0]);
    fila("[T-PIPE1] leidos=",n1);
    fila("[T-PIPE1] ultimo read=",ultimo_retorno);
    int st=0;esperar(pid,&st);
    fila("[T-PIPE1] estado hijo=",st);

    /* ── Caso 2: el lector usa O_NONBLOCK; el escritor debe seguir bloqueando ── */
    if(tuberia(fds)!=0){texto("[T-PIPE] pipe2 ERROR\n");salir(1);}
    long pid2=bifurcar();
    if(pid2==0){
        cerrar(fds[0]);
        sc3(33,fds[1],1,0); sc3(33,fds[1],2,0); cerrar(fds[1]);
        generador(400);
    }
    cerrar(fds[1]);
    fcntl(fds[0],F_SETFL,O_NONBLOCK);
    long n2=lector(fds[0],0);
    cerrar(fds[0]);
    fila("[T-PIPE2] leidos=",n2);
    fila("[T-PIPE2] ultimo read=",ultimo_retorno);
    int st2=0;esperar(pid2,&st2);
    fila("[T-PIPE2] estado hijo=",st2);

    /* ── Caso 3: el mismo, pero el lector va lento (tuberia se llena) ──── */
    if(tuberia(fds)!=0){texto("[T-PIPE] pipe3 ERROR\n");salir(1);}
    long pid3=bifurcar();
    if(pid3==0){
        cerrar(fds[0]);
        sc3(33,fds[1],1,0); sc3(33,fds[1],2,0); cerrar(fds[1]);
        generador(400);
    }
    cerrar(fds[1]);
    fcntl(fds[0],F_SETFL,O_NONBLOCK);
    long n3=lector(fds[0],0);
    cerrar(fds[0]);
    fila("[T-PIPE3] leidos=",n3);
    int st3=0;esperar(pid3,&st3);
    fila("[T-PIPE3] estado hijo=",st3);

    /* ── Caso 4: datos que viajan de verdad (escritor -> padre) ────────── */
    preparar(ruta,"4");
    long fd=abrir(ruta,O_WRONLY|O_CREAT|O_TRUNC,0644);
    if(fd<0){fila("[T-PIPE4] abrir fallo=",fd);}
    else{
        const char *m="hola desde el hijo\n";
        long w=escribir(fd,m,lon(m));
        fila("[T-PIPE4] escrito=",w);
        cerrar(fd);
    }
    texto("[T-PIPE] fin\n");
    salir(0);
}
