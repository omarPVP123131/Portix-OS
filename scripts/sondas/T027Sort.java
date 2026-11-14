// T-027: fuerza el camino donde abortó la JVM (SIGSEGV en código C1 de
// Integer.compareTo, justo en el Collections.sort de T010-7).
//
// El aborto de la sonda original aparece a ~1/10 pasadas y deja el proceso sin
// EC/CR2 en el registro. Esta sonda repite el patrón muchas veces en una sola
// pasada: calienta C1 con el mismo comparador, ordena 100 000 enteros en bucle,
// fuerza GC y vuelve a ordenar. Si el fallo del JIT es real, aquí sale muchas
// más veces por corrida y con el núcleo instrumentado queda registrado
// `[R3-EXC] ... EC= CR2=`.
//
// Compilar: javac --release 11 scripts/sondas/T027Sort.java -d /tmp/t027jc
import java.util.*;

public class T027Sort {
    static int fallos = 0;
    static void res(int n, boolean ok, String d) {
        System.out.println("T027S-" + n + (ok ? ": ok " : ": FALLO ") + d);
        if (!ok) fallos++;
    }

    public static void main(String[] args) throws Exception {
        int vueltas = args.length > 0 ? Integer.parseInt(args[0]) : 20;
        System.out.println("[t027s] inicio vueltas=" + vueltas
                + " vm=" + System.getProperty("java.vm.name")
                + " hilos=" + Runtime.getRuntime().availableProcessors());

        Random r = new Random(42);
        boolean todasOrdenadas = true;
        long t0 = System.nanoTime();

        for (int v = 0; v < vueltas; v++) {
            // Bucle caliente: el mismo Integer.compareTo que falló.
            List<Integer> l = new ArrayList<>(100000);
            for (int i = 0; i < 100000; i++) l.add(r.nextInt(1000000));
            Collections.sort(l);
            for (int i = 1; i < l.size(); i++) {
                if (l.get(i - 1) > l.get(i)) { todasOrdenadas = false; break; }
            }
            // Presión de GC, como en T010-7 (128 MB de basura).
            byte[][] basura = new byte[64][];
            for (int i = 0; i < 2000; i++) basura[i % 64] = new byte[64 * 1024];
            if (v % 5 == 0) {
                System.out.println("T027S-vuelta " + v + "/" + vueltas + " ok");
            }
        }
        long ms = (System.nanoTime() - t0) / 1_000_000;
        res(1, todasOrdenadas, vueltas + " ordenaciones de 100000 enteros, orden correcto");
        System.out.println("[t027s] " + ms + " ms de pared");
        if (fallos == 0) System.out.println("[T027S-PASS] " + vueltas + " vueltas de sort+GC sin aborto del JIT");
        else System.out.println("[T027S-FAIL] " + fallos + " fallos");
    }
}
