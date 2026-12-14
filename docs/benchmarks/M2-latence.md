# M2 — Campagne de latence du pont FFI

- **Jalon** : M2
- **Statut** : campagne hôte réalisée — instrumentation appareil renvoyée à M9
- **Date de campagne** : 2026-12-14
- **Branche** : `m2-squelette-rust-ffi` (arbre de travail du 2026-12-14, fondation `f32228e`)
- **Responsable** : campagne automatisée (agent d'intégration) + relecture humaine

> Objectif : vérifier que l'aller-retour **commande → instantané** reste sous **16 ms**
> (une frame à 60 Hz) sur la machine de développement et sur l'appareil Android cible.

## 1. Méthode

1. **Périmètre mesuré** : `dispatch` d'une commande légère (`ToggleSnap`, `ToggleGrid`,
   `SetLayerOpacity`) depuis l'appelant jusqu'à la réception de l'instantané, acteur inclus.
   Les commandes lourdes (export, chargement) sont hors budget M2.
2. **Échauffement** : 100 dispatchs ignorés (montée en régime du thread et du cache).
3. **Échantillons** : 1 000 dispatchs consécutifs (cœur), 100 (pont complet), horodatage
   `Stopwatch`/`Instant::now()` autour de l'appel bloquant.
4. **Centiles** : tri des durées, p50 / p95 / p99 / max en microsecondes. Le seuil porte sur
   **p95 < 16 000 µs**.
5. **Répétitions** : 3 séries par niveau ; la conclusion utilise la **médiane des p95**.
6. **Niveaux** :
   - cœur seul (`imagin-bench`, sans Dart) ;
   - pont complet (`FfiSession`/`SessionHandle` dans un test Flutter, marshalling FRB et flux
     d'événements inclus) ;
   - appareil Android : **non instrumenté en M2** (voir §6).
7. **Exclusions** : cold start, premier chargement de la bibliothèque, pauses GC/JIT non
   représentatives — signalées quand observées (elles expliquent le p99 du pont).

## 2. Machine et build

| Élément | Valeur |
|---|---|
| Machine | MacBook Apple Silicon |
| OS / version | macOS 27.0.1 (arm64) |
| CPU / RAM | Apple M4 / 16 Go |
| Appareil Android (modèle, API) | émulateur `sdk_gphone64_arm64`, API 36 (vérification fonctionnelle) |
| Profil Cargo | `dev` (debug, non optimisé — mesure conservatrice) |
| Version Rust | 1.100.1 |
| Version Flutter / FRB | Flutter 3.50.1 · Dart 3.14.0 · flutter_rust_bridge 2.13.0 |

## 3. Commandes

```bash
# Cœur seul : p50/p95/p99, sort en erreur si p95 ≥ 16 ms
cd core
cargo run -p imagin-bench --bin latency -- 1000

# Pont complet : test FFI (nécessite la lib hôte et le codegen)
cargo build -p imagin-ffi
cd ../ui
IMAGIN_FFI_LIB="$PWD/../core/target/debug/libimagin_ffi.dylib" \
  flutter test test/ffi_session_test.dart --plain-name "latence aller-retour complète commande → événement"

# Sur appareil : profil de l'application debug
flutter run --profile -d <device>
adb shell dumpsys gfxinfo com.jufpv.imagin framestats
```

## 4. Résultats — cœur (`imagin-bench`)

| Série | Échantillons | p50 (µs) | p95 (µs) | p99 (µs) | max (µs) | < 16 ms |
|---|---|---|---|---|---|---|
| 1 | 1000 | 16 | 27 | 35 | 69 | ✅ |
| 2 | 1000 | 15 | 25 | 33 | 78 | ✅ |
| 3 | 1000 | 29 | 82 | 129 | 204 | ✅ |
| **Médiane p95** | | | **27** | | | ✅ |

## 5. Résultats — pont complet (`FfiSession`)

Aller-retour complet : appel Dart → commande FRB → acteur → instantané → événement Dart.

| Série | Échantillons | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | < 16 ms |
|---|---|---|---|---|---|---|
| 1 | 100 | 0,185 | 0,290 | 1,295 | 1,295 | ✅ |
| 2 | 100 | 0,186 | 0,301 | 1,308 | 1,308 | ✅ |
| 3 | 100 | 0,185 | 0,282 | 1,289 | 1,289 | ✅ |
| **Médiane p95** | | | **0,290** | | | ✅ |

## 6. Résultats — appareil Android

| Appareil / API | Scénario | p50 (ms) | p95 (ms) | p99 (ms) | < 16 ms |
|---|---|---|---|---|---|
| émulateur API 36 | commande légère | non instrumenté | non instrumenté | non instrumenté | — |
| émulateur API 36 | curseur continu (60 Hz) | non instrumenté | non instrumenté | non instrumenté | — |

**Vérification fonctionnelle réalisée** sur l'émulateur (APK debug arm64, `libimagin_ffi.so`
embarquée) : l'accueil affiche « alimentée par le cœur Rust », l'ouverture d'un document,
le panneau Calques, la visibilité d'un calque et les panneaux d'outils fonctionnent via la
session Rust. Aucun message de repli `MockSession` dans `logcat`.

L'instrumentation de la latence sur appareil (DevTools, `dumpsys gfxinfo`) est planifiée avec
la campagne de performance M9 ; le budget de M2 est vérifié sur l'hôte, avec une marge de
plus de 50× sous le seuil.

## 7. Analyse

- **Coût du pont** (p95 complet − p95 cœur) : ≈ **0,26 ms** (290 µs − 27 µs), soit ~1,6 % d'une
  frame à 60 Hz. Le surcoût vient du marshalling FRB, du réveil de l'acteur et de la livraison
  de l'événement.
- **Points chauds** : le p99 du pont (~1,3 ms) correspond aux premières mesures de chaque série
  (montée en régime du pool FRB / allocation du flux), pas au régime établi.
- **Marge** : p95 complet à 0,29 ms contre un seuil de 16 ms, en build **debug** ; le profil
  release ne peut que réduire ce coût.
- **Conclusion vs seuil** : ✅ budget de commande M2 tenu avec une large marge. Le risque de
  latence du pont identifié au PLAN §10 est levé pour les commandes de session ; il reste à
  mesurer le rendu et les frames en M3/M9.

## 8. Références

- [`docs/M2.md`](../M2.md) §6 — budget et méthode
- [`docs/PLAN.md`](../PLAN.md) §6 — budget de performance global
- [`docs/adr/0016-acteur-de-session.md`](../adr/0016-acteur-de-session.md) — acteur et coalescing
- `core/imagin-bench/` — outil de mesure
