<div align="center">

<img src="website/play/icon-512.png" width="128" height="128" alt="Icône Pixelity">

# Pixelity

**Éditeur d'images par calques, complet et non destructif — sur Android, bientôt sur macOS.**

Calques non destructifs, plus de 30 effets, retouche avancée et rendu GPU temps réel
dans une interface pensée pour le tactile et le stylet. **100 % local, sans compte ni cloud.**

<a href="https://play.google.com/store/apps/details?id=fr.dynatech.pixelity">
  <img src="https://play.google.com/intl/fr/badges/static/images/badges/fr_badge_web_generic.png" alt="Disponible sur Google Play" height="68">
</a>

<sub>Android 7.0+ · Français / English / Español · macOS en préparation</sub>

<br><br>

<img src="website/play/feature-graphic-1024x500.png" alt="Pixelity — éditeur d'images par calques" width="760">

</div>

---

## Aperçu

<p align="center">
  <img src="website/play/screenshots/01-home.png" width="19%" alt="Accueil : nouveaux documents, récents et modèles">
  <img src="website/play/screenshots/02-editor.png" width="19%" alt="Éditeur : canevas plein cadre, calques et panneaux flottants">
  <img src="website/play/screenshots/03-adjustments.png" width="19%" alt="Réglages : exposition, niveaux, courbes, couleur et histogramme">
  <img src="website/play/screenshots/04-effects.png" width="19%" alt="Effets : 31 effets non destructifs classés par catégories">
  <img src="website/play/screenshots/05-color.png" width="19%" alt="Couleur : roue chromatique, harmonies et nuancier">
</p>

## Ce que vous pouvez faire avec Pixelity

- **Calques non destructifs** — calques raster et vectoriels, groupes, masques bitmap et
  vectoriels, écrêtage, styles de calque (contours, ombres, lueurs, biseau) et **27 modes
  de fusion**.
- **Couleur maîtrisée** — espace de travail linéaire, profils ICC (sRGB, Display P3,
  Adobe RGB), **18 réglages** non destructifs, niveaux, courbes, calques de réglage,
  avant/après et histogramme.
- **Vecteur et texte** — 10 formes, plume et plume libre, édition de nœuds, opérations
  booléennes, texte enrichi, texte sur tracé et **20 polices OFL** intégrées.
- **Effets et retouche** — **31 effets empilables** et non destructifs (flous, distorsions,
  stylisation…), réparation PatchMatch, tampon de clonage, estompe, super-résolution
  ×1,5 à ×4, suppression d'arrière-plan, amélioration et recadrage automatiques.
- **Rendu temps réel** — moteur GPU [`wgpu`](docs/GPU.md) actif par défaut, surface
  zéro-copie sur Android et repli CPU automatique sur hôte. Le canevas suit le doigt et le
  stylet (pression et inclinaison).
- **Formats et interopérabilité** — import JPEG, PNG, WebP, TIFF, HEIC, SVG et PSD ;
  export PNG, JPEG, WebP sans perte, TIFF, SVG et PSD ; format natif `.pixelity` sans perte
  avec sauvegarde automatique et reprise après crash.
- **Vie privée** — aucune donnée collectée, aucun compte, aucun traqueur, aucune publicité.
  Vos images ne quittent jamais votre appareil. Voir la
  [politique de confidentialité](website/privacy.html).

## Soutenir Pixelity

Pixelity est un projet indépendant. Si l'application vous plaît et vous est utile, la
meilleure façon de soutenir son développement est de **l'acheter sur Google Play** : chaque
achat aide à financer les prochaines versions, le portage macOS et les nouvelles
fonctionnalités.

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=fr.dynatech.pixelity"><strong>Acheter Pixelity sur Google Play →</strong></a>
</p>

---

## Développement

Cœur métier en **Rust** (architecture hexagonale), interface en **Flutter**, pont typé
`flutter_rust_bridge` v2 (contrat FFI 0.7.0).

### État des jalons

| Jalon | État |
|---|---|
| M1 — Interface complète (Flutter, session locale) | ✅ |
| M2 — Squelette Rust + pont FFI | ✅ |
| M3 — Domaine document, tuiles, composition, undo | ✅ |
| M4 — Outils de base (sélection, pinceau, recadrage) | ✅ |
| M5 — Couleur et réglages | ✅ |
| M6 — I/O et persistance | ✅ |
| M7 — Vecteur et texte | ✅ |
| M8 — Effets, retouche et automatisation | ✅ |
| M9 — Rendu GPU, performance, accessibilité et finition | 🟡 en cours |
| M10 — Portage macOS | ⬜ |
| M11 — Intégration IA locale (facultative) | 🔵 ultérieur |

Focus actuels : finalisation des mesures Android, parité GPU/CPU stricte, accessibilité et
portage macOS. La **compatibilité PSD** est partiellement livrée (import et export PSD avec
rapport de conversion) ; voir [`psd_compatibility.md`](psd_compatibility.md) et
[`docs/adr/0036`](docs/adr/0036-format-natif-pixelity-et-convertisseur-psd.md).

### Architecture

| Crate / module | Rôle |
|---|---|
| `core/pixelity-core` | Domaine pur : document, calques, tuiles, couleur/profils, réglages, historique, sélections, pinceau, recadrage, vecteur, texte, styles, effets |
| `core/pixelity-app` | Cas d'usage, ports, session, archive et journal |
| `core/pixelity-render-cpu` | Rendu CPU déterministe, rastérisation, polices OFL, goldens, benchmarks |
| `core/pixelity-render-gpu` | Rendu temps réel `wgpu` et surface zéro-copie Android |
| `core/pixelity-io` | Codecs PNG/JPEG/WebP/TIFF/HEIC, EXIF/ICC, `.pixelity`, PSD, SVG, WAL |
| `core/pixelity-color` | Profils ICC, conversions `lcms2`, validation ΔE00 |
| `core/pixelity-ffi` | Pont Flutter (seul crate exposé à Dart), contrat 0.7.0 |
| `ui/` | Application Flutter (Android d'abord, macOS à venir) |
| `website/` | Site vitrine statique et visuels Google Play |
| `docs/` | Architecture, rapports de jalons, spécifications, ADR, benchmarks |
| `tools/` | Outillage (parité, comparaison d'images, mesures Android, build APK) |

```
core/                Workspace Rust (cœur hexagonal)
  pixelity-core/       Domaine pur
  pixelity-app/        Cas d'usage + ports
  pixelity-render-cpu/ Rendu CPU déterministe
  pixelity-render-gpu/ Rendu GPU wgpu
  pixelity-io/         Codecs et persistance
  pixelity-color/      Gestion couleur ICC
  pixelity-ffi/        Pont Flutter
  pixelity-bench/      Mesures de latence
ui/                  Application Flutter
  lib/                 core · features · ui
  lib/src/rust/        Bindings Dart générés par flutter_rust_bridge
  rust_builder/        Intégration Gradle (cargokit) de la crate FFI
  android/             Projet Android (NDK, SAF + FileProvider, surface zéro-copie)
docs/                Documentation technique
website/             Site vitrine statique
tools/               Outillage
```

### Documentation

Index complet : [`docs/README.md`](docs/README.md).

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — architecture hexagonale, crates, FFI, rendu, persistance
- [`docs/FEATURES.md`](docs/FEATURES.md) — inventaire fonctionnel priorisé
- [`docs/PARITY.md`](docs/PARITY.md) — tableau de bord de la parité fonctionnelle (généré)
- [`docs/GPU.md`](docs/GPU.md) — spécification du backend GPU et du transport zéro-copie
- [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md) — budgets, mesures hôte et campagne Android
- [`docs/ANDROID.md`](docs/ANDROID.md) — build, signature et intégration Android
- [`docs/M9.md`](docs/M9.md) — état du jalon M9 (GPU, performance, finition)
- [`docs/adr/`](docs/adr/README.md) — décisions d'architecture
- [`docs/benchmarks/`](docs/benchmarks/) — rapports de mesures (M3, M4, M5, M6, M8, M9, Fold 8, PSD)
- [`docs/analysis/specs/`](docs/analysis/specs/) — spécifications fonctionnelles détaillées
- [`tools/README.md`](tools/README.md) — outillage de parité et de comparaison
- [`core/README.md`](core/README.md) — cœur Rust : rôle des crates et commandes
- [`ui/README.md`](ui/README.md) — application Flutter
- [`website/README.md`](website/README.md) — site vitrine et visuels Play Store

### Construire depuis les sources

Prérequis : Rust stable récent, Flutter stable, Android SDK/NDK, `cargo-ndk`,
`flutter_rust_bridge_codegen`, un appareil Android ou un émulateur API 31+.

```bash
# APK Android signés (arm64, armv7, x86_64) dans dist/
./tools/build_apk.sh --split-per-abi

# Bundle Play Store (.aab)
./tools/build_apk.sh --appbundle
```

Signature, keystore, vérification et installation : [`docs/ANDROID.md`](docs/ANDROID.md).
Sans `ui/android/key.properties`, le build retombe sur la clé de debug. Les APK, le bundle et
leurs empreintes sont déposés dans `dist/` (non versionné).

```bash
# Vérifications Rust + Flutter + FFI
./tools/check.sh

# Tests de l'outillage (Node.js)
node --test tools/gen_parity.test.mjs tools/compare/*.test.mjs
```

Les captures d'écran sont générées par le code de l'application
(`PIXELITY_SCREENSHOTS=1 flutter test --update-goldens test/screenshots_test.dart`).
