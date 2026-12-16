// kernel/src/mem/plain.rs
//
// [T-224] Vistas de bytes de tipos «planos», para copiar estructuras desde y hacia
// el espacio de usuario sin un bloque `unsafe` en cada llamada.
//
// Antes cada syscall que copiaba una estructura hacía su propio
// `slice::from_raw_parts(&x as *const T as *const u8, size_of::<T>())`: unas
// ochenta veces solo en `syscall/mod.rs`, cada una con la misma condición sin
// escribir en ningún sitio. Y la condición no siempre se cumplía: una estructura
// con bytes de relleno (`Flock` tenía 8) copiaba al usuario bytes sin
// inicializar, que para Rust es comportamiento indefinido y en la práctica una
// fuga de memoria del núcleo.
//
// Ahora la condición se escribe una vez, en el rasgo `Plain`, y la comprueba el
// compilador: `plain_struct!` declara la estructura y falla al compilar si tiene
// relleno o un campo que no sea plano. Las funciones de abajo son seguras.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use core::mem::size_of;

/// Tipo sin bytes de relleno en el que cualquier secuencia de bytes de su tamaño
/// es un valor válido. Para él, verlo como `[u8]` y escribirlo desde un `[u8]`
/// cualquiera es correcto.
///
/// # Safety
///
/// Solo para tipos `Copy` sin relleno (todos sus bytes pertenecen a un campo) cuyos
/// campos son también `Plain`. Ni `bool`, ni `char`, ni enumeraciones, ni
/// referencias o punteros no nulos. Para estructuras, usa `plain_struct!`, que lo
/// comprueba al compilar.
pub unsafe trait Plain: Copy {}

macro_rules! impl_plain_for_primitives {
    ($($t:ty),* $(,)?) => {
        $(
            // SAFETY: entero primitivo: sin relleno y todo patrón de bits es válido.
            unsafe impl Plain for $t {}
        )*
    };
}
impl_plain_for_primitives!(u8, i8, u16, i16, u32, i32, u64, i64, u128, i128, usize, isize);

// SAFETY: un array no tiene relleno entre elementos (su tamaño es `N * size_of::<T>()`)
// y cada elemento es `Plain`.
unsafe impl<T: Plain, const N: usize> Plain for [T; N] {}

/// Declara una estructura y la marca `Plain`, con dos comprobaciones al compilar:
/// cada campo es `Plain`, y el tamaño de la estructura es la suma del de sus
/// campos (es decir, no hay relleno). Si la estructura necesita relleno para su
/// ABI, se declara como campo explícito (`_pad: u32`), que se inicializa a cero.
macro_rules! plain_struct {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $( $(#[$field_meta:meta])* $field_vis:vis $field:ident : $field_ty:ty ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        $vis struct $name {
            $( $(#[$field_meta])* $field_vis $field : $field_ty ),*
        }

        // SAFETY: las aserciones de abajo comprueban al compilar que cada campo es
        // `Plain` y que no hay relleno; `Plain: Copy` exige además que sea `Copy`.
        unsafe impl $crate::mem::plain::Plain for $name {}

        const _: () = {
            const fn assert_plain<T: $crate::mem::plain::Plain>() {}
            $( assert_plain::<$field_ty>(); )*
            assert!(
                core::mem::size_of::<$name>() == 0 $( + core::mem::size_of::<$field_ty>() )*,
                concat!(stringify!($name), " tiene bytes de relleno: decláralos como campos"),
            );
        };
    };
}
pub(crate) use plain_struct;

/// Bytes de `value`.
#[inline]
pub fn as_bytes<T: Plain>(value: &T) -> &[u8] {
    // SAFETY: `value` es una referencia válida de `size_of::<T>()` bytes, todos
    // inicializados porque `T: Plain` no tiene relleno; el préstamo dura lo mismo.
    unsafe { core::slice::from_raw_parts(value as *const T as *const u8, size_of::<T>()) }
}

/// Bytes de `value`, escribibles: cualquier contenido deja un `T` válido.
#[inline]
pub fn as_bytes_mut<T: Plain>(value: &mut T) -> &mut [u8] {
    // SAFETY: como en `as_bytes`, con préstamo exclusivo; `T: Plain` acepta
    // cualquier patrón de bits, así que escribir bytes no puede dejarlo inválido.
    unsafe { core::slice::from_raw_parts_mut(value as *mut T as *mut u8, size_of::<T>()) }
}

/// Bytes de una rodaja de valores planos.
#[inline]
pub fn slice_as_bytes<T: Plain>(values: &[T]) -> &[u8] {
    // SAFETY: una rodaja es contigua y sin relleno entre elementos; mide
    // `size_of_val(values)` bytes, todos inicializados (`T: Plain`).
    unsafe { core::slice::from_raw_parts(values.as_ptr() as *const u8, core::mem::size_of_val(values)) }
}

/// Bytes de una rodaja de valores planos, escribibles.
#[inline]
pub fn slice_as_bytes_mut<T: Plain>(values: &mut [T]) -> &mut [u8] {
    // SAFETY: como en `slice_as_bytes`, con préstamo exclusivo; `T: Plain` acepta
    // cualquier patrón de bits.
    unsafe { core::slice::from_raw_parts_mut(values.as_mut_ptr() as *mut u8, core::mem::size_of_val(values)) }
}

/// Lee un `T` del principio de `bytes`, sin exigir alineamiento. `None` si no
/// llega a `size_of::<T>()` bytes.
#[inline]
pub fn read_from<T: Plain>(bytes: &[u8]) -> Option<T> {
    if bytes.len() < size_of::<T>() { return None; }
    // SAFETY: hay al menos `size_of::<T>()` bytes inicializados y legibles;
    // `read_unaligned` no pide alineamiento y `T: Plain` acepta cualquier contenido.
    Some(unsafe { core::ptr::read_unaligned(bytes.as_ptr() as *const T) })
}

/// Un `T` con todos sus bytes a cero (válido por ser `Plain`).
#[inline]
pub fn zeroed<T: Plain>() -> T {
    // SAFETY: `T: Plain` acepta cualquier patrón de bits, también todo ceros.
    unsafe { core::mem::zeroed() }
}
