// kernel/src/util/chacha20.rs — Bloque de ChaCha20 (RFC 8439 §2.3) para el CSPRNG del núcleo.
//
// [T-059, RFC-0007] Sólo la función de bloque: el generador (`util/random.rs`) la usa para
// expandir la semilla y para borrar su clave en cada petición. Sin `unsafe` ni dependencias del
// núcleo, para que `scripts/test_t059_chacha20_host.py` la compile en el anfitrión y la compare
// con los vectores de la RFC 8439. La copia de `portix-rt` (TLS 1.3) es de espacio de usuario.

/// "expand 32-byte k" en cuatro palabras little-endian.
const CONSTANTS: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

#[inline(always)]
fn quarter_round(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]); s[d] ^= s[a]; s[d] = s[d].rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]); s[b] ^= s[c]; s[b] = s[b].rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]); s[d] ^= s[a]; s[d] = s[d].rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]); s[b] ^= s[c]; s[b] = s[b].rotate_left(7);
}

/// Un bloque de 64 bytes: 20 rondas sobre clave, contador y nonce, más el estado inicial.
pub fn block(key: &[u32; 8], counter: u32, nonce: &[u32; 3]) -> [u8; 64] {
    let mut init = [0u32; 16];
    init[..4].copy_from_slice(&CONSTANTS);
    init[4..12].copy_from_slice(key);
    init[12] = counter;
    init[13..].copy_from_slice(nonce);
    let mut s = init;
    for _ in 0..10 {
        quarter_round(&mut s, 0, 4, 8, 12);
        quarter_round(&mut s, 1, 5, 9, 13);
        quarter_round(&mut s, 2, 6, 10, 14);
        quarter_round(&mut s, 3, 7, 11, 15);
        quarter_round(&mut s, 0, 5, 10, 15);
        quarter_round(&mut s, 1, 6, 11, 12);
        quarter_round(&mut s, 2, 7, 8, 13);
        quarter_round(&mut s, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for (i, word) in s.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.wrapping_add(init[i]).to_le_bytes());
    }
    out
}

/// Las 8 primeras palabras de un bloque: la clave nueva cuando el generador borra la anterior.
pub fn key_from(bytes: &[u8]) -> [u32; 8] {
    let mut key = [0u32; 8];
    for (i, word) in key.iter_mut().enumerate() {
        *word = u32::from_le_bytes([bytes[i * 4], bytes[i * 4 + 1], bytes[i * 4 + 2], bytes[i * 4 + 3]]);
    }
    key
}

/// Generador con borrado de clave («fast key erasure»): cada petición saca primero un bloque
/// cuyos 32 primeros bytes sustituyen a la clave y después la salida con la clave vieja, que no
/// queda en memoria. Quien lea el estado más tarde no reconstruye lo que ya se entregó.
pub struct KeyErasingGenerator {
    key: [u32; 8],
    requests: u64,
}

impl KeyErasingGenerator {
    pub const fn empty() -> Self {
        Self { key: [0; 8], requests: 0 }
    }

    /// Clave a partir de la semilla: un bloque con la semilla como clave y `salt` como nonce
    /// (mezcla los 256 bits de la CPU con las muestras del TSC).
    pub fn seed(&mut self, material: &[u32; 8], salt: &[u32; 3]) {
        self.key = key_from(&block(material, 0, salt));
        self.requests = 0;
    }

    /// Resiembra: la entropía nueva se suma a la clave actual, que no se pierde.
    pub fn reseed(&mut self, material: &[u32; 8], salt: &[u32; 3]) {
        let mut mixed = self.key;
        for (k, m) in mixed.iter_mut().zip(material.iter()) {
            *k ^= *m;
        }
        self.seed(&mixed, salt);
    }

    /// Peticiones atendidas desde la última siembra.
    pub fn requests(&self) -> u64 {
        self.requests
    }

    /// Llena `out` (hasta 64 KiB por petición). `extra` va en el nonce (el TSC del momento).
    pub fn fill(&mut self, out: &mut [u8], extra: u32) {
        self.requests = self.requests.wrapping_add(1);
        let nonce = [self.requests as u32, (self.requests >> 32) as u32, extra];
        let mut old = self.key;
        self.key = key_from(&block(&old, 0, &nonce));
        for (i, chunk) in out.chunks_mut(64).enumerate() {
            let b = block(&old, i as u32 + 1, &nonce);
            chunk.copy_from_slice(&b[..chunk.len()]);
        }
        // La clave vieja tampoco se queda en la pila (`black_box`: el compilador no quita el borrado).
        old = [0; 8];
        core::hint::black_box(&old);
    }
}
