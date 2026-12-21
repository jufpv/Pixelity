//! Enregistrement JNI des surfaces Android pour le chemin zéro-copie.
//!
//! Ce module est volontairement le **seul** endroit de `pixelity-ffi` autorisé à
//! utiliser `unsafe` (`#[allow(unsafe_code)]` posé sur la déclaration de module
//! dans `lib.rs`). Il confine strictement les appels JNI/NDK :
//!
//! - conversion `Surface` Java -> `ANativeWindow*` via
//!   `ANativeWindow_fromSurface` (référence acquise, libérée par
//!   `ANativeWindow_release` au désenregistrement) ;
//! - registre global `surfaceId -> fenêtre native` ;
//! - fournisseur `raw-window-handle` pour `wgpu::Surface`, qui acquiert sa
//!   propre référence `ANativeWindow_acquire` et la libère à son `Drop`.
//!
//! Aucun pixel n'est lu ni copié ici : Kotlin/Flutter reste propriétaire du
//! cycle de vie de la surface ; le renderer GPU ne reçoit qu'un handle de
//! fenêtre valide.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, OnceLock};

use jni::objects::JObject;
use jni::sys::{jboolean, jint, jlong, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use ndk_sys::{
    ANativeWindow, ANativeWindow_acquire, ANativeWindow_fromSurface, ANativeWindow_release,
};

/// Référence possédée à un `ANativeWindow` (une acquisition = un `release`).
struct NativeWindowRef {
    ptr: NonNull<c_void>,
}

// SAFETY: `ANativeWindow` est un handle NDK refcompté ; toutes les opérations
// effectuées depuis un autre thread (utilisation par wgpu, `release` au Drop)
// sont autorisées par l'API NDK tant que la référence possédée est vivante.
unsafe impl Send for NativeWindowRef {}
unsafe impl Sync for NativeWindowRef {}

impl NativeWindowRef {
    /// Prend possession d'une référence déjà acquise (`ANativeWindow_fromSurface`).
    ///
    /// # Safety
    /// `ptr` doit être soit nul, soit une référence `ANativeWindow` acquise
    /// dont l'appelant transfère la propriété.
    unsafe fn from_acquired_raw(ptr: *mut ANativeWindow) -> Option<Self> {
        NonNull::new(ptr.cast::<c_void>()).map(|ptr| Self { ptr })
    }

    /// Acquiert une référence supplémentaire (`ANativeWindow_acquire`).
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    fn acquire(&self) -> Self {
        // SAFETY: `self.ptr` référence un `ANativeWindow` vivant ; acquire
        // incrémente son compteur de références.
        unsafe { ANativeWindow_acquire(self.raw()) };
        Self { ptr: self.ptr }
    }

    fn raw(&self) -> *mut ANativeWindow {
        self.ptr.as_ptr().cast::<ANativeWindow>()
    }
}

impl Drop for NativeWindowRef {
    fn drop(&mut self) {
        // SAFETY: cette instance possède exactement une référence acquise par
        // `ANativeWindow_fromSurface` ou `ANativeWindow_acquire` ; release la
        // rend une seule fois.
        unsafe { ANativeWindow_release(self.raw()) };
    }
}

struct RegisteredSurface {
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    window: Arc<NativeWindowRef>,
    width: u32,
    height: u32,
}

fn registry() -> &'static Mutex<HashMap<u64, RegisteredSurface>> {
    static SURFACES: OnceLock<Mutex<HashMap<u64, RegisteredSurface>>> = OnceLock::new();
    SURFACES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_registry() -> std::sync::MutexGuard<'static, HashMap<u64, RegisteredSurface>> {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn positive_dimension(value: jint) -> Option<u32> {
    (value > 0).then_some(value as u32)
}

fn surface_key(surface_id: jlong) -> Option<u64> {
    u64::try_from(surface_id).ok()
}

/// Enregistre une `android.view.Surface` sous `surfaceId`.
///
/// Correspond à `nativeRegisterSurface(surfaceId: Long, surface: Surface, width: Int, height: Int): Boolean`.
/// Retourne vrai si la fenêtre native a été acquise et enregistrée.
#[no_mangle]
pub extern "system" fn Java_fr_dynatech_pixelity_ZeroCopyTexturePlugin_nativeRegisterSurface<
    'local,
>(
    env: JNIEnv<'local>,
    _class: JObject<'local>,
    surface_id: jlong,
    surface: JObject<'local>,
    width: jint,
    height: jint,
) -> jboolean {
    let Some(key) = surface_key(surface_id) else {
        return JNI_FALSE;
    };
    let (Some(width), Some(height)) = (positive_dimension(width), positive_dimension(height))
    else {
        return JNI_FALSE;
    };
    if surface.as_raw().is_null() {
        return JNI_FALSE;
    }

    // SAFETY: `env.get_native_interface()` et `surface.as_raw()` sont valides
    // pendant toute la durée de cet appel JNI. `ANativeWindow_fromSurface`
    // retourne une nouvelle référence (`ANativeWindow_release` requise) ou nul.
    let native = unsafe { ANativeWindow_fromSurface(env.get_native_interface(), surface.as_raw()) };
    // SAFETY: la référence retournée par `ANativeWindow_fromSurface` est
    // acquise et sa propriété est transférée à `NativeWindowRef`.
    let Some(window) = (unsafe { NativeWindowRef::from_acquired_raw(native) }) else {
        return JNI_FALSE;
    };

    let entry = RegisteredSurface {
        window: Arc::new(window),
        width,
        height,
    };
    let previous = lock_registry().insert(key, entry);
    // Libère l'ancienne surface éventuelle hors verrou.
    drop(previous);
    JNI_TRUE
}

/// Met à jour la taille physique enregistrée pour `surfaceId`.
///
/// Correspond à `nativeResizeSurface(surfaceId: Long, width: Int, height: Int)`.
#[no_mangle]
pub extern "system" fn Java_fr_dynatech_pixelity_ZeroCopyTexturePlugin_nativeResizeSurface<
    'local,
>(
    _env: JNIEnv<'local>,
    _class: JObject<'local>,
    surface_id: jlong,
    width: jint,
    height: jint,
) {
    let Some(key) = surface_key(surface_id) else {
        return;
    };
    let (Some(width), Some(height)) = (positive_dimension(width), positive_dimension(height))
    else {
        return;
    };
    if let Some(entry) = lock_registry().get_mut(&key) {
        entry.width = width;
        entry.height = height;
    }
}

/// Désenregistre la surface `surfaceId` et relâche sa référence `ANativeWindow`.
///
/// Correspond à `nativeUnregisterSurface(surfaceId: Long)`.
#[no_mangle]
pub extern "system" fn Java_fr_dynatech_pixelity_ZeroCopyTexturePlugin_nativeUnregisterSurface<
    'local,
>(
    _env: JNIEnv<'local>,
    _class: JObject<'local>,
    surface_id: jlong,
) {
    let Some(key) = surface_key(surface_id) else {
        return;
    };
    let removed = lock_registry().remove(&key);
    // `ANativeWindow_release` est appelé par le `Drop` de la dernière
    // référence ; si un provider wgpu en détient encore une (acquire distinct),
    // la fenêtre reste valide jusqu'à son détachement.
    drop(removed);
}

/// Taille physique courante d'une surface enregistrée.
pub(crate) fn surface_size(surface_id: u64) -> Option<(u32, u32)> {
    let entry = lock_registry()
        .get(&surface_id)
        .map(|entry| (entry.width, entry.height));
    entry
}

/// Construit la cible de surface GPU pour une surface enregistrée.
///
/// Acquiert une référence `ANativeWindow` indépendante de celle du registre :
/// un `nativeUnregisterSurface` concurrent ne peut pas invalider la fenêtre
/// pendant que `wgpu::Surface` vit.
#[cfg(feature = "gpu")]
pub(crate) fn acquire_surface_target(
    surface_id: u64,
) -> Option<Box<dyn pixelity_app::ports::ViewportSurfaceTarget>> {
    let window = {
        let map = lock_registry();
        map.get(&surface_id)?.window.acquire()
    };
    let provider = AndroidWindowProvider { window };
    Some(Box::new(
        pixelity_render_gpu::GpuViewportSurfaceTarget::new(Box::new(provider)),
    ))
}

#[cfg(feature = "gpu")]
struct AndroidWindowProvider {
    window: NativeWindowRef,
}

#[cfg(feature = "gpu")]
impl pixelity_render_gpu::ViewportSurfaceProvider for AndroidWindowProvider {
    fn display_handle(
        &self,
    ) -> Result<
        pixelity_render_gpu::wgpu::rwh::DisplayHandle<'_>,
        pixelity_render_gpu::wgpu::rwh::HandleError,
    > {
        Ok(pixelity_render_gpu::wgpu::rwh::DisplayHandle::android())
    }

    fn window_handle(
        &self,
    ) -> Result<
        pixelity_render_gpu::wgpu::rwh::WindowHandle<'_>,
        pixelity_render_gpu::wgpu::rwh::HandleError,
    > {
        use pixelity_render_gpu::wgpu::rwh::{
            AndroidNdkWindowHandle, RawWindowHandle, WindowHandle,
        };
        let handle = AndroidNdkWindowHandle::new(self.window.ptr);
        let raw = RawWindowHandle::AndroidNdk(handle);
        // SAFETY: `self.window` possède une référence `ANativeWindow` acquise
        // et vivante pendant toute la durée de vie du provider ; `wgpu` garde
        // le provider avec la surface créée. Le pointeur est non nul et issu
        // de `ANativeWindow_fromSurface`.
        unsafe { Ok(WindowHandle::borrow_raw(raw)) }
    }
}
