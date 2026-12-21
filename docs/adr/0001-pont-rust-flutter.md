# ADR-0001 — Pont Rust ↔ Flutter : `flutter_rust_bridge` v2

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : D2 (cadrage), D4 (agents IA), revue humaine
- **Jalon** : M2

## Contexte

M1 a figé le contrat `PixelitySession` (`ui/lib/domain/session.dart`) et l'a implémenté avec
`MockSession`. M2 doit brancher le cœur Rust derrière **ce même contrat**, sans réécrire les
écrans ni déplacer de logique métier dans Dart.

Contraintes :

- Android d'abord (arm64 + x86_64), macOS ensuite ; le binaire Rust est compilé par le build
  Gradle de l'application, pas par une étape manuelle.
- Aucune règle métier dans Dart ; l'état de vérité vit dans Rust.
- Erreurs **typées** (code stable + message), jamais de `panic!` qui traverse la frontière.
- Commandes asynchrones : le thread UI Dart ne doit jamais bloquer.
- Flux d'événements coalescé : un curseur peut émettre à 60 Hz et plus.
- Budget : latence de commande < 16 ms (aller-retour commande → instantané).
- Écosystème M1 : pas de `freezed` ni de génération de modèles Dart existante.

`docs/ARCHITECTURE.md` section 6 esquissait une API à **une seule** méthode
`dispatch(PixelityCommand)` avec des événements génériques. Ce contrat n'a jamais été implémenté :
`PixelitySession` a été figé en M1 sous forme de méthodes explicites (une par intention).

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — `dart:ffi` manuel | zéro dépendance, contrôle total | marshalling et `unsafe` à écrire à la main, streams/erreurs à réinventer, coût de maintenance élevé | Moyen |
| B — `flutter_rust_bridge` v2 | codegen Rust↔Dart, async natif, streams, types opaques, erreurs personnalisées, intégration Gradle (cargokit) | dépendance à un générateur, code généré volumineux, versions à épingler | Faible |
| C — `uniffi` | schéma IDL, bindings multi-langages, bonne compatibilité Kotlin/Swift | support Dart communautaire, streams moins naturels, intégration Flutter à câbler | Moyen |
| D — C ABI + platform channels | séparation nette, outillage Android standard | double marshalling (C → Kotlin → Dart), latence et complexité, pas de types riches | Élevé |

## Décision

**Option B — `flutter_rust_bridge` v2, épinglé à `2.13.0`** (dépendance workspace `=2.13.0`).

Paramètres concrets :

1. **Handle opaque** `SessionHandle` : Dart ne voit jamais l'état Rust ; il détient une poignée
   qui possède l'acteur de session (voir ADR-0016). Un handle par document ouvert.
2. **Commandes asynchrones typées** : une fonction FFI par méthode de `PixelitySession`
   (`createDocument`, `toggleRulers`, `setLayerOpacity`, `undo`…), avec des arguments plats.
   L'appel est `Future` côté Dart et s'exécute hors du thread UI.
3. **Flux d'événements** : `Stream<SessionEventDto>` alimenté par l'acteur ; chaque événement
   porte `generation`, `kind` et un instantané complet. Le coalescing est fait côté Rust
   (un événement par lot de commandes), pas dans Dart.
4. **Erreur typée** : struct `PixelityError { code, message, detail? }`, miroir de
   `SessionError` (`pixelity-app`), générée en Dart comme `PixelityError implements FrbException`.
   Les codes sont stables et testés (`no_document`, `invalid_history_index`, `session_closed`…).
5. **DTO plats au boundary** : structs de transfert (`LayerDto`, `HistoryEntryDto`,
   `SessionSnapshotDto`…) avec `String`/`u32`/`f64`/`bool` et enums miroir. **Pas de types de
   domaine exposés**, pas de `freezed` : les classes Dart générées suffisent et restent
   remplaçables. Le mapping domaine → DTO est explicite dans `pixelity-ffi`.
6. **Android via cargokit** : `flutter_rust_bridge_codegen integrate` crée `ui/rust_builder/` ;
   Gradle compile la crate `pixelity-ffi` pour les ABI demandées, sans script manuel. Le script
   `tools/build_rust_android.sh` reste un outil de diagnostic hors Gradle.

### Écart assumé avec `docs/ARCHITECTURE.md` section 6

Le section 6 initial proposait `dispatch(PixelityCommand)` (un canal unique, switch de commandes côté
Rust). La décision retient **une méthode typée par intention**, en correspondance 1:1 avec
`PixelitySession` :

- `PixelitySession` est **gelé depuis M1** (ADR-0008) : les écrans appellent déjà
  `session.toggleGrid()`, `session.setLayerOpacity(id, v)`, etc. Un `dispatch` générique
  imposerait soit de réécrire tous les points d'appel, soit un adaptateur Dart qui reconstruit
  un DTO de commande pour chaque méthode — sans bénéfice.
- Les méthodes typées donnent des signatures vérifiées à la compilation et des erreurs de
  conversion localisées dans `pixelity-ffi`, au lieu d'un `match` central sur une enum large.
- L'ordre des commandes reste garanti par l'acteur (canal FIFO), donc le modèle d'exécution
  décrit au §5 ne change pas.
- `requestViewport` / `Frame` du section 6 sont **reportés à M3** : M2 ne produit pas encore de pixels.
  Le section 6 d'`ARCHITECTURE.md` a été mis à jour pour refléter cette surface réelle.

## Conséquences

- Positives : bascule `MockSession` → `FfiSession` par injection, sans toucher aux écrans ;
  erreurs et streams natifs ; build Android intégré ; surface testable (test FFI avec
  `PIXELITY_FFI_LIB`).
- Négatives / dette assumée : dépendance à la version de FRB et à son code généré
  (`ui/lib/src/rust/**`, non édité à la main) ; duplication DTO ↔ domaine à maintenir ;
  la génération doit être relancée quand la surface Rust change ; pas encore de zéro-copie
  pour les frames (M8).
- Impacts : `core/pixelity-ffi` (seul crate exposé), `ui/lib/src/rust/**` (généré),
  `ui/rust_builder/**` (cargokit), `ui/test/ffi_session_test.dart`, CI Flutter et Android.
  Licence : FRB est MIT/Apache-2.0, compatible avec la liste blanche `cargo-deny`.
- Correctifs cargokit : les packages Cargo à tiret (`pixelity-ffi`) produisent des artefacts à
  underscore (`libpixelity_ffi.so` / `.a`) ; cargokit comparait le nom brut, n'embarquait pas la
  bibliothèque Android et produisait un nom de lib statique incorrect sur macOS.
  `artifacts_provider.dart` et `build_pod.dart` normalisent désormais le nom
  (`replaceAll('-', '_')`). Ces correctifs locaux sont à reporter lors d'une mise à jour de
  cargokit, et vérifiés par `unzip -l <apk> | grep libpixelity_ffi` et un build macOS debug.

## Réversibilité

Coût **moyen** : l'interface Dart (`PixelitySession`) et les écrans ne changent pas. Revenir à
`uniffi` ou à une C ABI manuelle implique de réécrire `pixelity-ffi`, de régénérer les bindings et
d'adapter le seul `FfiSession`, en conservant l'acteur et les DTO. Conditions de révision :
latence du pont > budget sur appareil cible, blocage de version FRB, ou besoin de frames
zéro-copie (le chemin M8 pourra contourner FRB pour les textures uniquement).

## Références

- `docs/ARCHITECTURE.md` (session et concurrence), section 6 (contrat FFI)
- `docs/adr/0008-ui-first.md` (contrat `PixelitySession` gelé)
- `docs/adr/0016-acteur-de-session.md` (propriétaire de l'état, coalescing)
- `docs/M2.md`, §8 (CI)
- `core/pixelity-ffi/`, `ui/lib/domain/session.dart`
