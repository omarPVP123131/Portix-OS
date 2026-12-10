# T-151 — Antes

Commit `102713e`. Inventario completo en [`inventario.md`](inventario.md).

## Lo que había

- **13 módulos del núcleo se compilaban y no los llamaba nadie** (3313 líneas):
  - Wi-Fi 7 y Bluetooth 5.4 (`wifi_80211.rs`), ext4 con diario, tmpfs con cuotas, ISO 9660, una ext2
    antigua y una caché de sectores;
  - TLS 1.3 del núcleo (`crypto/`), cortafuegos, emulador ANSI, pantalla de excepción;
  - servidor de audio multicanal 5.1/7.1, audio dúplex y un `FileHandle` de FAT32.
  Sus cabeceras prometían soporte.
- **`/dev/dsp` tiraba las muestras.** El arranque anunciaba «activado sintetizador de audio virtual
  PCM» y «/dev/snd/pcmC0D0p registrados exitosamente»; ese nodo no existe. Tres pruebas que cuentan
  decían «dma streaming verified», y la 2723 pasaba aunque `/dev/dsp` no existiera:

  ```rust
  let written = if let Ok(dsp) = portix_rt::File::open("/dev/dsp", portix_rt::O_WRONLY) {
      dsp.write(&pcm_buf).unwrap_or(128)
  } else {
      128
  };
  if written == 128 { println!("[TEST 2723] audio hardware dma streaming and pcm device verified ...") }
  ```

- **La orden `cache`** de la terminal del núcleo mostraba «Page Cache: 0 aciertos, 0 fallos» de la
  caché muerta. El paso 15 de la comprobación del escritorio (un chequeo que cuenta) exigía esa línea.
- **`drivers/gpu/mod.rs`** prometía «VRAM TTM/GEM, vallas y anillos DMA»; solo hay *dumb buffers*.

## La guardia nueva, sobre este commit

`python3 -m unittest -v scripts.test_modulos_vivos` (con `scripts/test_modulos_vivos.py` copiado
sobre `102713e`):

```
test_2723_no_aprueba_si_dsp_falla ... FAIL
test_el_arranque_no_anuncia_lo_que_no_existe ... FAIL
test_las_pruebas_de_dsp_no_dicen_dma ... FAIL
test_cada_modulo_tiene_quien_lo_use ... FAIL
test_ninguna_cabecera_promete_la_pila_gpu_que_no_existe ... FAIL
Ran 5 tests in 4.207s
FAILED (failures=5)
```

La lista de huérfanos que da la primera prueba (nueve ficheros; la ext2 antigua, la caché, el audio
multicanal y el dúplex no salen porque otro módulo se llama igual o porque su `init` sí tenía
llamada, y se encontraron a mano):

```
console/terminal/ansi.rs
crypto/mod.rs
drivers/net/wifi_80211.rs
drivers/storage/ext4.rs
drivers/storage/file_handle.rs
drivers/storage/iso9660.rs
drivers/storage/tmpfs.rs
net/firewall.rs
ui/exception.rs
```
