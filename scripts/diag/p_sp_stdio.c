/* Diagnostico del stdio por socketpair: escribe con el descriptor devuelto por
 * socketpair(); si el kernel no le entrega los numeros de fd correctos, aqui se
 * ve como -EBADF mientras que usar dup2() a 1/2 si funciona. */
static long sc(long n,long a,long b,long c,long d){long r;
 register long r10 __asm__("r10")=d;
 __asm__ volatile("syscall":"=a"(r):"a"(n),"D"(a),"S"(b),"d"(c),"r"(r10):"rcx","r11","memory");return r;}
#define leer(f,b,n)   sc(0,(long)(f),(long)(b),(long)(n),0)
#define escribir(f,b,n) sc(1,(long)(f),(long)(b),(long)(n),0)
#define cerrar(f)     sc(3,(long)(f),0,0,0)
#define dup2(a,b)     sc(33,(long)(a),(long)(b),0,0)
#define par(p)        sc(53,1,1,0,(long)(p))
#define bifurcar()    sc(57,0,0,0,0)
#define salir(c)      sc(60,(long)(c),0,0,0)
#define esperar(p,s)  sc(61,(long)(p),(long)(s),0,0)

static unsigned long lon(const char*s){unsigned long n=0;while(s[n])n++;return n;}
static void texto(const char*s){escribir(1,s,lon(s));}
static void num(long v){char b[24];int i=23;int neg=0;b[i--]=0;if(v<0){neg=1;v=-v;}
 if(v==0)b[i--]='0';
 while(v>0){b[i--]=(char)('0'+v%10);v/=10;}
 if(neg)b[i--]='-';
 escribir(1,b+i+1,22-i);}
static void fila(const char*p,long v){texto(p);num(v);texto("\n");}

void _start(void){
    int sv[2]; char buf[64];
    texto("[T-SF] inicio\n");
    if(par(sv)!=0){ texto("[T-SF] socketpair ERROR\n"); salir(1); }
    fila("[T-SF] sv0=",sv[0]); fila("[T-SF] sv1=",sv[1]);
    /* 1. escribir en el numero devuelto (como hace uv/cmake) */
    long w=escribir(sv[1],"hola-directo\n",13);
    fila("[T-SF] write(sv1)=",w);
    /* 2. leer desde el otro extremo */
    long r=leer(sv[0],buf,64);
    fila("[T-SF] read(sv0)=",r);
    if(r>0){ texto("[T-SF] recibido: "); escribir(1,buf,r); texto("\n"); }
    /* 3. cerrar y comprobar EOF */
    cerrar(sv[1]);
    r=leer(sv[0],buf,64);
    fila("[T-SF] EOF tras cerrar sv1 (debe ser 0) =",r);
    cerrar(sv[0]);
    /* 4. ahora dup2 a 1/2 como hace mi otra prueba */
    int sv2[2];
    par(sv2);
    fila("[T-SF] sv2: ",sv2[0]); fila("[T-SF] sv2: ",sv2[1]);
    long pid=bifurcar();
    if(pid==0){ cerrar(sv2[0]); dup2(sv2[1],1); dup2(sv2[1],2); cerrar(sv2[1]);
        texto("hola por dup2\n"); salir(0); }
    cerrar(sv2[1]);
    long tot=0;
    while((r=leer(sv2[0],buf,64))>0) tot+=r;
    fila("[T-SF] dup2: leidos=",tot);
    int st=0; esperar(pid,&st); fila("[T-SF] dup2: estado=",st);
    texto("[T-SF] fin\n");
    salir(0);
}
