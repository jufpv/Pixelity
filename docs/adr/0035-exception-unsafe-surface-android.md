# ADR-0035 — Exception `unsafe` confinée à l'adaptateur JNI/NDK de surface Android

- **Statut** : accepté
- **Date** : 2026-12-16
- **Décideurs** : architecture cœur, rendu GPU, plateforme Android
- **Jalon** : M9 (complète l'ADR-0034)

## Contexte

L'ADR-0034 prévoyait le chemin zéro-copie `TextureRegistry.SurfaceProducer` →
`wgpu::Surface` tout en conservant `#![forbid(unsafe_code)]` dans tous les crates du
workspace. La mise en œuvre réelle montre qu'un `Surface` Android fourni par le
`TextureRegistry` Flutter n'est pas exposé comme un handle sûr `raw-window-handle` : il
faut appeler les fonctions NDK/JNI `ANativeWindow_fromSurface`, `ANativeWindow_acquire`
et `ANativeWindow_release` pour obtenir et conserver le handle natif.

## Décision

1. **Le workspace conserve `unsafe_code = "forbid"` par défaut.** Tous les crates et
   modules restent sûrs, en particulier `pixelity-render-gpu` (`#![forbid(unsafe_code)]`),
   `pixelity-app`, `pixelity-render-cpu` et le reste de `pixelity-ffi`.
2. **Une seule exception ciblée** : le module `core/pixelity-ffi/src/android_surface.rs`,
   compilé uniquement pour `target_os = "android"`, déclare localement
   `#[allow(unsafe_code)]`. Il contient uniquement :
   - les trois points d'entrée JNI `nativeRegisterSurface`, `nativeResizeSurface`,
     `nativeUnregisterSurface` de `ZeroCopyTexturePlugin` ;
   - la conversion `Surface` → `ANativeWindow*` et la gestion de sa référence
     (registre global `u64 → { ANativeWindow*, width, height }`) ;
   - un fournisseur de handles `raw-window-handle` qui acquiert une référence
     indépendante (`ANativeWindow_acquire`) pour `wgpu` et la libère au `Drop`
     (`ANativeWindow_release`), afin qu'un `nativeUnregisterSurface` ne puisse pas
     invalider une `wgpu::Surface` vivante.
3. **Invariants autour de l'exception** :
   - aucune autre opération `unsafe` n'est autorisée dans le workspace ;
   - toute donnée brute est encapsulée dans un type propriétaire dont le `Drop` libère
     la référence NDK ; les erreurs JNI/NDK se traduisent par `None`/`false` et le repli
     automatique sur le chemin readback `request_viewport` ;
   - `pixelity-render-gpu` ne manipule que des handles sûrs et reste couvert par la CI
     d'architecture.
4. **Cycle de vie** : le plugin Kotlin enregistre la surface à la création et lors des
   callbacks `SurfaceProducer`, la désenregistre à la destruction/libération ; le
   renderer détache la `wgpu::Surface` sur `Lost`, `surfaceDestroyed` ou `release`.
5. **Validation** : compilation hôte sans Android inchangée, `cargo ndk -t arm64-v8a
   check -p pixelity-ffi --features gpu` et tests d'architecture vérifiant que
   `unsafe_code` reste interdit hors `android_surface.rs`.

## Conséquences

- Le gain principal (présentation directe sans readback) est possible sans ouvrir
  `unsafe` au reste du cœur graphique.
- L'audit de sécurité se limite à un fichier Android court et documenté ; toute
  extension hors de ce fichier exige un nouvel ADR.
- Sur hôte/tests, le chemin CPU/readback reste le repli si le pont JNI ou la surface est
  indisponible ; sur Android strict, l'échec est explicite (erreur typée/écran bloquant).

## Références

- ADR-0034 (rendu GPU `wgpu` et zéro-copie Android, clause de sécurité amendée)
- `core/pixelity-ffi/src/android_surface.rs`
- `core/pixelity-render-gpu/src/surface.rs`
- `ui/android/app/src/main/kotlin/fr/dynatech/pixelity/ZeroCopyTexturePlugin.kt`
