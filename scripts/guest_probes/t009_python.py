# Sonda Python (fase posterior a nasm): corre sobre el CPython 3.13 REAL de Debian trixie
# instalado con `pkg deb-add python3-minimal` (libpython3.13 + libc6 + libexpat + zlib + ssl
# sin modificar, cargados por el ld-linux de Debian). Ejercita lo que un script corriente
# pide al núcleo: hilos de verdad (pthread por debajo), locks (futex), colas, ficheros,
# subprocess (fork+execve+pipes+waitpid), tiempo y señales.
import os, sys, time, threading, queue, signal, subprocess, hashlib, json

failures = 0
def result(n, ok, detail):
    global failures
    print(f"T009-{n}: {'ok' if ok else 'FALLO'} {detail}", flush=True)
    if not ok: failures += 1

print(f"[t009] CPython {sys.version.split()[0]} de Debian sobre Portix: pid={os.getpid()} tid={threading.get_native_id()} exe={sys.executable}", flush=True)

# 1. 4 hilos x 20000 bajo Lock
total = 0; lock = threading.Lock()
def add():
    global total
    for _ in range(20000):
        with lock: total += 1
hs = [threading.Thread(target=add) for _ in range(4)]
for h in hs: h.start()
for h in hs: h.join()
result(1, total == 80000, f"4 threading.Thread x 20000 bajo Lock = {total}")

# 2. Condition ping-pong
cond = threading.Condition(); turn = [0]; laps = [0]
def pong():
    for _ in range(200):
        with cond:
            cond.wait_for(lambda: turn[0] == 1)
            laps[0] += 1; turn[0] = 0; cond.notify()
h = threading.Thread(target=pong); h.start()
for _ in range(200):
    with cond:
        turn[0] = 1; cond.notify()
        cond.wait_for(lambda: turn[0] == 0)
h.join()
result(2, laps[0] == 200, f"ping-pong con Condition: {laps[0]} vueltas")

# 3. queue productor/consumidor + native_id distintos
q = queue.Queue(); ids = set()
def producer(p):
    ids.add(threading.get_native_id())
    for k in range(1000): q.put(p * 1000 + k)
    q.put(None)
hs = [threading.Thread(target=producer, args=(p,)) for p in range(3)]
for h in hs: h.start()
end = 0; n = 0; running_sum = 0
while end < 3:
    v = q.get()
    if v is None: end += 1
    else: n += 1; running_sum += v
for h in hs: h.join()
result(3, n == 3000 and running_sum == sum(range(3000)) and len(ids) == 3 and os.getpid() not in ids,
          f"queue: {n} mensajes, suma {running_sum}, {len(ids)} native_id distintos del pid")

# 4. ficheros en ext2 + hashlib
path = "/usr/local/t009.txt"
data = "".join(f"linea {i}\n" for i in range(500))
with open(path, "w") as f: f.write(data)
with open(path) as f: read = f.read()
h = hashlib.sha256(read.encode()).hexdigest()
result(4, read == data and os.stat(path).st_size == len(data), f"fichero de {len(data)} B escrito y releido en ext2, sha256={h[:16]}")

# 5. subprocess (fork + execve + pipes + waitpid) con un binario de Debian
r = subprocess.run(["/usr/bin/python3.13", "-c", "import sys; print(sum(range(101))); sys.exit(7)"], capture_output=True, text=True)
result(5, r.returncode == 7 and r.stdout.strip() == "5050", f"subprocess: hijo python devolvio rc={r.returncode} stdout={r.stdout.strip()!r}")

# 6. time.sleep en hilo medido con monotonic
t0 = time.monotonic()
h = threading.Thread(target=lambda: time.sleep(0.3)); h.start(); h.join()
ms = (time.monotonic() - t0) * 1000
result(6, 290 <= ms < 3000, f"time.sleep(0.3) en un hilo midio {ms:.0f} ms")

# 7. señal: SIGALRM entregada al hilo principal mientras otro hilo trabaja
received = []
signal.signal(signal.SIGALRM, lambda s, f: received.append(s))
busy = threading.Thread(target=lambda: sum(range(2_000_000))); busy.start()
signal.setitimer(signal.ITIMER_REAL, 0.1)
t0 = time.monotonic()
while not received and time.monotonic() - t0 < 3: time.sleep(0.01)
busy.join()
result(7, received == [signal.SIGALRM], f"SIGALRM de setitimer entregada al hilo principal: {received}")

# 8. json + excepción cruzando hilos (ThreadPoolExecutor no está en python3-minimal: se usa Thread)
box = {}
def job():
    try:
        json.loads("{malformado")
    except json.JSONDecodeError as e:
        box["err"] = type(e).__name__
    box["json"] = json.dumps({"os": "Portix", "n": [1, 2, 3]}, sort_keys=True)
h = threading.Thread(target=job); h.start(); h.join()
result(8, box.get("err") == "JSONDecodeError" and box.get("json") == '{"n": [1, 2, 3], "os": "Portix"}', f"json en hilo: {box}")

if failures == 0:
    print("[T009-PASS] CPython 3.13 de Debian sin modificar: threading, Lock, Condition, queue, ficheros, subprocess, sleep, SIGALRM, json", flush=True)
    sys.exit(0)
print(f"[T009-FAIL] {failures} comprobaciones fallaron", flush=True)
sys.exit(1)
