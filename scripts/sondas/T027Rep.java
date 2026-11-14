// T-027: disparador del aborto de HotSpot. NO es un extracto: reproduce la
// secuencia COMPLETA de T010Java (hilos+pool+queue+fichero+sleep+NPE+GC+sort)
// dentro de un bucle, en un solo proceso y con la misma forma de 11 hilos.
//
// Motivo medido: el aborto apareció a ~1/10 pasadas de T010Java, justo tras
// T010-6 (NPE) y antes de T010-7 (sort). Repetir SOLO el sort 150 veces no lo
// reprodujo (cero abortos), así que el disparador no es el sort aislado: es la
// secuencia con su estado acumulado (hilos vivos, GC, caché de C1/C2).
//
// El núcleo instrumentado publica `[R3-EXC] ... EC= CR2=` en el fallo FATAL,
// que es el dato que falta para atribuirlo.
//
// Compilar: javac -encoding UTF-8 --release 11 scripts/sondas/T027Rep.java -d build/packages
import java.io.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;

public class T027Rep {
    static int fallos = 0;
    static void res(String etq, boolean ok, String d) {
        System.out.println("T027R-" + etq + (ok ? ": ok " : ": FALLO ") + d);
        if (!ok) fallos++;
    }
    // Método caliente con comprobación de nulo implícita (el `push` del caso).
    static int largo(String s) { return s.length(); }

    static void ciclo(int v) throws Exception {
        // 1. hilos + mutex
        final int[] c = {0};
        Thread[] hs = new Thread[4];
        for (int i = 0; i < 4; i++) {
            hs[i] = new Thread(() -> { for (int k = 0; k < 20000; k++) synchronized (c) { c[0]++; } }, "sonda-" + i);
            hs[i].start();
        }
        for (Thread h : hs) h.join();
        if (c[0] != 80000) { res("1", false, "mutex=" + c[0]); return; }

        // 2. pool + futex
        ExecutorService ex = Executors.newFixedThreadPool(3);
        List<Future<Integer>> fs = new ArrayList<>();
        for (int i = 0; i < 6; i++) {
            final int k = i;
            fs.add(ex.submit(() -> { int s = 0; for (int j = 0; j < k * 1000 + 1; j++) s += j; return s; }));
        }
        long suma = 0; for (Future<Integer> f : fs) suma += f.get();
        ex.shutdown();
        if (!ex.awaitTermination(30, TimeUnit.SECONDS)) { res("2", false, "pool no terminó"); return; }

        // 3. BlockingQueue
        BlockingQueue<Integer> q = new LinkedBlockingQueue<>(300);
        Thread prod = new Thread(() -> { try { for (int i = 0; i < 300; i++) q.put(i); } catch (Exception e) {} });
        prod.start(); int qs = 0; for (int i = 0; i < 300; i++) qs += q.take();
        prod.join();

        // 4. fichero ext2
        File f = new File("/usr/local/t027r-" + v + ".txt");
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 2000; i++) sb.append("linea ").append(i).append('\n');
        Files.write(f.toPath(), sb.toString().getBytes("UTF-8"));
        List<String> ls = Files.readAllLines(f.toPath());
        Files.delete(f.toPath());
        if (ls.size() != 2000 || !ls.get(1999).equals("linea 1999")) { res("4", false, "fichero"); return; }

        // 5. sleep
        Thread.sleep(50);

        // 6. NPE implícitas: el ruido que cegaba el diagnóstico.
        int npe = 0; String[] arr = new String[]{"abc", null};
        for (int i = 0; i < 200000; i++) { try { largo(arr[i & 1]); } catch (NullPointerException e) { npe++; } }
        if (npe != 100000) { res("6", false, "npe=" + npe); return; }

        // 7. sort + GC (donde se vio el aborto)
        Random r = new Random(42); List<Integer> l = new ArrayList<>(100000);
        for (int i = 0; i < 100000; i++) l.add(r.nextInt(1000000));
        Collections.sort(l);
        for (int i = 1; i < l.size(); i++) if (l.get(i - 1) > l.get(i)) { res("7", false, "desordenado"); return; }
        byte[][] basura = new byte[64][];
        for (int i = 0; i < 2000; i++) basura[i % 64] = new byte[64 * 1024];
    }

    public static void main(String[] args) throws Exception {
        int vueltas = args.length > 0 ? Integer.parseInt(args[0]) : 30;
        System.out.println("[t027r] inicio vueltas=" + vueltas
                + " vm=" + System.getProperty("java.vm.name")
                + " hilos=" + Runtime.getRuntime().availableProcessors());
        long t0 = System.nanoTime();
        for (int v = 0; v < vueltas; v++) {
            ciclo(v);
            if (v % 2 == 0) System.out.println("T027R-vuelta " + v + "/" + vueltas + " ok");
        }
        long ms = (System.nanoTime() - t0) / 1_000_000;
        System.out.println("[t027r] " + ms + " ms de pared, fallos=" + fallos);
        System.out.println(fallos == 0
            ? "[T027R-PASS] " + vueltas + " ciclos completos de la secuencia T010Java sin aborto"
            : "[T027R-FAIL] " + fallos + " fallos");
    }
}
