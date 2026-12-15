/* Reproduce el stdio de CMake: socketpair(AF_UNIX) + fork + salida grande.
 * Comprueba (1) que el hijo escribe todo sin EAGAIN, (2) que el padre ve EOF
 * (read=0) al cerrar el hijo, (3) que waitpid devuelve. */
static long sc3(long n,long a,long b,long c){long r;
 __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c):"rcx","r11","memory");return r;}
#define leer(f,b,n)  sc3(0,(long)(f),(long)(b),(long)(n))
#define escribir(f,b,n) sc3(1,(long)(f),(long)(b),(long)(n))
#define cerrar(f)    sc3(3,(long)(f),0,0)
#define dup2(a,b)    sc3(33,(long)(a),(long)(b),0)
static long sc4(long n,long a,long b,long c,long d){long r;
 register long r10 __asm__("r10") = d;
 __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10):"rcx","r11","memory");return r;}
#define par(p)       sc4(53,1,1,0,(long)(p))   /* socketpair(AF_UNIX,SOCK_STREAM,0,sv) */
#define bifurcar()   sc3(57,0,0,0)
#define salir(c)     sc3(60,(long)(c),0,0)
#define esperar(p,s) sc3(61,(long)(p),(long)(s),0)
#define __NR_futex 202

static unsigned long lon(const char*s){unsigned long n=0;while(s[n])n++;return n;}
static void texto(const char*s){escribir(1,s,lon(s));}
static void num(long v){char b[24];int i=23;int neg=0;b[i--]=0;if(v<0){neg=1;v=-v;}
 if(v==0)b[i--]='0';
 while(v>0){b[i--]=(char)('0'+v%10);v/=10;}
 if(neg)b[i--]='-';
 escribir(1,b+i+1,22-i);}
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

void _start(void){
    texto("[T-SP] inicio\n");
    int sv[2];
    long r=par(sv);
    fila("[T-SP] socketpair=",r);
    if(r!=0){texto("[T-SP] fin\n");salir(1);}
    fila("[T-SP] sv0=",sv[0]); fila("[T-SP] sv1=",sv[1]);
    long pid=bifurcar();
    if(pid==0){
        cerrar(sv[0]);
        dup2(sv[1],1); dup2(sv[1],2); cerrar(sv[1]);
        hijo_escribe(370);
    }
    cerrar(sv[1]);
    char buf[1024]; long total=0; long ultimo=1; long vueltas=0;
    while(ultimo>0){ ultimo=leer(sv[0],buf,sizeof buf); if(ultimo>0)total+=ultimo; vueltas++;
        if(vueltas>100000){texto("[T-SP] DEMASIADAS VUELTAS\n");break;} }
    fila("[T-SP] leidos=",total);
    fila("[T-SP] ultimo read=",ultimo);
    cerrar(sv[0]);
    int st=0; esperar(pid,&st);
    fila("[T-SP] estado hijo=",st);
    texto("[T-SP] fin\n");
    salir(0);
}
