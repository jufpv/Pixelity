# ImagIN — Plan directeur

| | |
|---|---|
| Version | 0.1 |
| Date | 2026-12-14 |
| Référence fonctionnelle | Pixelmator Pro pour macOS 26 (guide utilisateur Apple v5.0, `support.apple.com/guide/pixelmator-pro`) |
| Cibles | Android (prioritaire) puis macOS |
| Stack | Rust (cœur hexgonal) + Flutter (UI) |
| Hypothèse d'effort | 1 développeur senior à plein temps, assisté par IA. Les durées sont en **semaines-dev**. |

---

## 1. Objectif et non-objectifs

### 1.1 Objectif

Produire un éditeur d'images par calques **crédible pour un usage professionnel léger**, qui atteint la
**parité de capacités** avec Pixelmator Pro sur un sous-ensemble défini, avec une UX **adaptée au tactile**
et à Android — pas une copie pixel à pixel de l'interface macOS.

« Parité de capacités » = pour chaque fonction retenue, même intention, même résultat perceptuel,
mêmes garde-fous (non destructif, précision, performance).

### 1.2 Non-objectifs (v1 Android)

- Cloner l'apparence macOS/iPadOS (chrome, icônes, animations signature).
- Lire/écrire le format propriétaire `.pxd`.
- Synchronisation cloud inter-appareils, extension Photos, Universal Control.
- IA générative (texte→image) — dépendance externe, hors périmètre initial.
- Vidéo, templates/mockups commerciaux, catalogue de 750 RAW.
- Parité Apple Pencil (mais support stylet Android actif : pression, inclinaison, latence).

### 1.3 Critère de réussite v1

Douze parcours canoniques (§7.4) réalisables de bout en bout sur une tablette Android de milieu de gamme,
avec un rendu validé par comparaison automatique (§7.1) et un budget de performance respecté (§6).

---

## 2. Cadrage clean-room

Le terme est employé au sens strict, avec une limite assumée : un solo-développeur ne peut pas
matérialiser deux équipes étanches. Nous appliquons donc une **clean-room documentaire** :

| Règle | Application |
|---|---|
| Source de vérité = documentation publique + observation du comportement | Guide Apple, pages marketing, notes de version, captures d'écran, tutoriels vidéo publics |
| Interdit | Décompilation, désassemblage, inspection de binaires, dump de ressources, extraction d'assets/polices/icônes, rétro-ingénierie du format `.pxd` |
| Interdit | Copier du texte de documentation au-delà de la citation courte, reprendre le vocabulaire de marque dans l'UI |
| Séparation | `reference/` (captures, notes d'observation) est **hors dépôt** ; le code et les specs n'en dépendent jamais à la compilation |
| Traçabilité | Chaque spécification cite sa source publique ; chaque fonctionnalité a une fiche avec entrées/sorties observées |
| Noms | Domaine nommé indépendamment (`Document`, `TileLayer`, `AdjustmentLayer`…), jamais par mimétisme d'API interne |

Détail opérationnel, modèles de fiches et journal de preuves : `docs/clean-room/PROTOCOL.md`.

> ⚠️ **Point à arbitrer** : la contrainte clean-room protège contre la contrefaçon de code, pas contre
> les risques de marque ou de brevet. Le nom du produit, l'iconographie et les libellés doivent être
> propres (voir §11, décision D3). Une revue juridique avant toute publication est recommandée.

---

## 3. Méthode : quatre boucles

```
   ┌──────────────┐   ┌──────────────┐   ┌──────────────┐   ┌──────────────┐
   │  1. ANALYSER │──▶│ 2. SPÉCIFIER │──▶│ 3. DÉVELOPPER│──▶│ 4. COMPARER  │
   └──────────────┘   └──────────────┘   └──────────────┘   └──────┬───────┘
          ▲                                                        │
          └──────────────── écart mesuré, retour au besoin ◀───────┘
```

1. **Analyser** — inventorier les fonctions depuis les sources publiques, capturer les états d'écran,
   relever les paramètres (nom, plage, défaut, pas), les gestes, les limites.
2. **Spécifier** — transformer l'observation en spécification testable : modèle de domaine, formules,
   cas limites, critères d'acceptation. Aucun code avant spec validée sur les opérateurs sensibles.
3. **Développer** — implémentation Rust + UI Flutter, tests unitaires, goldens, benchmarks.
4. **Comparer** — exécution des scénarios, diff d'images, mesures, scorecard de parité, tickets d'écart.

Chaque boucle se termine par un **artefact versionné** : fiche de spec, golden, rapport de diff.

---

## 4. Phase 0 — Analyse et référentiel (1,5–2 semaines)

### 4.1 Inventaire documentaire

| Source | Usage | Volume |
|---|---|---|
| Guide utilisateur Apple (Mac) | Comportements, paramètres, raccourcis | ~120 pages, TOC récupérée |
| Pages marketing Pixelmator Pro | Promesse produit, catégories de fonctions | 1 page riche, 8 sections |
| Fiches App Store (Mac/iPad) | Captures officielles, ordre des fonctions | ~20 captures |
| Notes de version / « What's new » | Priorités récentes, fonctions phares | à collecter |
| Tutoriels vidéo officiels | Séquences d'usage, états intermédiaires | sélection de 20 |

Livrable : `docs/analysis/SOURCES.md` — table des sources avec date de consultation, langue, version.

### 4.2 Extraction structurée (fiches outil)

Une fiche par outil / réglage / effet, au format `docs/analysis/specs/<domaine>/<outil>.md` :

```yaml
id: ADJ-CURVES
source: https://support.apple.com/guide/pixelmator-pro/pix0accab39b/mac
intention: correction tonale par courbe par canal
entrées: [courbe RGB, courbes R/G/B, point noir/blanc, interpolation]
paramètres:
  - nom observé: "Input/Output"
    type: point normalisé [0..1] × [0..1]
    contrainte: 2 à 16 points, x strictement croissant
comportement: non destructif, appliqué en linéaire, preview basse résolution puis pleine résolution
limites observées: crénelage en 8 bits, comportement sur calques masqués
critères d'acceptation: [deltaE moyen ≤ 1.0, monotonicité, pas de clipping non demandé]
```

Couverture cible Phase 0 : 60 fiches (les 12 parcours canoniques + tous les opérateurs du MVP).

### 4.3 Récupération des captures

Pipeline décrit dans `docs/reference/CAPTURE.md`, outillé par `tools/refcap.mjs` :

- captures des pages du guide et des fiches App Store (images officielles) ;
- captures d'écran **réalisées avec l'application de référence** sur Mac pour les états non documentés
  (panneaux ouverts, valeurs par défaut, états d'erreur) ;
- nommage normalisé, manifeste JSON avec URL, date, hash, dimensions, version de l'app observée ;
- stockage dans `reference/` **gitignored**, jamais committé, jamais embarqué dans l'app.

Livrable : `reference/manifest.json` + `docs/analysis/CAPTURES.md` (index lisible, sans binaires).

### 4.4 Listing de fonctionnalités et priorisation

`docs/FEATURES.md` — matrice initiale (~95 lignes) avec : domaine, fonction, source, cible
(MVP / V1 / V2 / hors), substitut propre pour les fonctions Apple-spécifiques, critère d'acceptation.

### 4.5 Modèle de domaine candidat

Glossaire + diagramme : `Document → Layer[] (Raster | Vector | Text | Group | Adjustment | Video)`,
`Mask`, `Selection`, `Style`, `AdjustmentStack`, `History`, `Tile`, `ColorSpace`, `Recipe`.

### 4.6 Spécifications d'écran Android (adaptation, pas clonage)

- 1 écran principal : canevas plein écran + barre d'outils contextuelle + tiroirs calques/réglages.
- Adaptation tactile : cibles ≥ 48 dp, gestes (2 doigts = pan/zoom, appui long = pipette, etc.).
- Composants Material 3, thème sombre par défaut, mode tablette 2 volets.
- Livrable : `docs/analysis/screens/*.md` + wireframes (ASCII/Mermaid), pas de maquette avant M1.

### 4.7 Porte G0

- [ ] Matrice `FEATURES.md` arbitrée et gelée pour le MVP
- [ ] 12 parcours canoniques écrits (entrées, étapes, sortie attendue)
- [ ] Protocole clean-room signé, manifeste de captures constitué
- [ ] 5 ADR fondateurs acceptés (FFI, rendu, couleur, persistance, ML)
- [ ] Budget de performance validé sur appareil cible réel

---

## 5. Développement — jalons

### M1 — Squelette technique (2–3 sem)

- Workspace Cargo, crates vides mais compilantes, `cargo deny`, `clippy -D warnings`, `rustfmt`.
- Pont `flutter_rust_bridge` v2 : un aller-retour de commande + un flux d'événements.
- App Flutter Android : navigation, thème, écran vide, injection des dépendances.
- Canevas : zoom/pan fluide sur une image de test, `RepaintBoundary` + tuiles.
- CI : build Android arm64 + x86_64, tests Rust, `flutter analyze`, goldens.
- **DoD** : APK debug installable, 60 fps sur image 12 MP, latence de commande < 16 ms.

### M2 — Cœur document et composition (3–4 sem)

- Modèle de document immuable/COW, arbre de calques, groupes, propriétés.
- Tuiles 256×256, cache LRU, budget mémoire, dirty-rect.
- Composition CPU déterministe : 27 modes de fusion documentés, alpha prémultiplié linéaire.
- Historique par commandes réversibles, coalescence des gestes, undo/redo illimité journalisé.
- Rendu de référence + premiers goldens (SSIM/ΔE00).
- **DoD** : 8 calques 12 MP composites en < 120 ms, goldens verts, undo sans fuite mémoire.

### M3 — Outils de base (3–4 sem)

- Sélections : rectangle, ellipse, lasso, polygone, baguette magique (tolérance, contigu), inversion,
  feather, grow/shrink ; masque de sélection affiché en marching ants.
- Pinceau/gomme : moteur de tracé (espacement, dureté, opacité, flux), pression et inclinaison stylet,
  lissage, stabilisation, tampon de couleur, pipette.
- Recadrage/redressement, transformation libre (déplacer, échelle, rotation, flip, déformation).
- **DoD** : trait continu sans trou à 120 Hz d'échantillonnage, input-to-photon < 50 ms,
  recadrage non destructif réversible.

### M4 — Couleur et réglages (3–4 sem)

- Espace de travail linéaire, profils ICC (sRGB, Display P3, Adobe RGB), conversion via `lcms2`.
- Réglages : balance des blancs, exposition/luminosité/contraste, HSL, vibrance/saturation,
  niveaux, courbes, mélangeur de canaux, clarté/texture sélective, color grading, N&B,
  remplacement de couleur, inversion, LUT 3D, presets.
- Calques de réglage + masques, fusion de réglages, comparaison avant/après.
- **DoD** : ΔE00 moyen ≤ 1.0 et max ≤ 3.0 vs référence sur le corpus ; sliders à 30 fps en preview.

### M5 — I/O et persistance (2–3 sem)

- Décodage JPEG/PNG/WebP/TIFF/HEIC, EXIF, orientation, ICC embarqué ; RAW via adaptateur optionnel.
- Format natif `.imgn` (conteneur ZIP, manifeste versionné, tuiles + masques + recettes).
- Export PNG/JPEG/WebP + profils, redimensionnement, métadonnées ; partage Android (SAF, `ShareSheet`).
- Autosave et reprise après crash (journal WAL).
- **DoD** : aller-retour sans perte, ouverture 12 MP < 1,5 s, export 12 MP < 800 ms.

### M6 — Vecteur et texte (4–5 sem)

- Formes intelligentes, plume (Bézier), plume libre, édition de nœuds, opérations booléennes.
- Texte : rendu (HarfBuzz via `cosmic-text`/`swash`), styles, alignement, espacement, ligatures,
  texte sur tracé, texte circulaire, conversion en contour.
- Styles de calque : contour, ombre portée, ombre interne, remplissage, dégradés.
- **DoD** : rendu texte identique à ±1 px sur 20 polices libres, édition de nœuds à 60 fps.

### M7 — Retouche assistée (3–4 sem)

- Réparation/clone par synthèse de patchs (PatchMatch), brosses lumière/ombre/netteté/saturation.
- Débruitage, débanding, redressement automatique, recadrage suggéré.
- Détourage de sujet (modèle ONNX embarqué ou segmentation classique + raffinement).
- Super-résolution ×2 (modèle ONNX quantifié, optionnel en téléchargement).
- **DoD** : modèles < 30 Mo, inférence < 2 s sur 12 MP, licence des modèles compatible.

### M8 — Parité, performance, finition (3–4 sem)

- Tableau de bord `docs/PARITY.md` généré depuis les tests ; chasse aux écarts.
- Optimisations : rendu GPU (wgpu/Vulkan) pour le viewport, zéro-copie via texture, tâches annulables.
- Accessibilité (TalkBack, cibles, contraste), localisation FR/EN, tablette, mode paysage.
- **DoD** : ≥ 90 % des fonctions MVP validées, budget §6 tenu, 0 crash sur 8 h de session.

### M9 — macOS (après v1)

- Backend wgpu Metal, fenêtres multi-documents, menus, raccourcis clavier, drag & drop, presse-papiers.
- Réutilisation intégrale du cœur ; UI Flutter adaptée (volets redimensionnables).

---

## 6. Budget de performance (appareil cible : tablette Android 2023+, API 31+)

| Scénario | Cible |
|---|---|
| Ouverture 12 MP JPEG (affichage complet) | ≤ 1,5 s |
| Pan/zoom document 12 MP | 60 fps, ≤ 8 ms côté Rust |
| Trait de pinceau 2048² | 60 fps, input-to-photon ≤ 50 ms |
| Slider de réglage (preview écran) | ≥ 30 fps |
| Application d'un réglage pleine résolution 12 MP | ≤ 300 ms |
| Composition 8 calques 12 MP | ≤ 120 ms |
| Export JPEG qualité 90, 12 MP | ≤ 800 ms |
| Mémoire, document 24 MP / 8 calques | ≤ 1,5 Go |
| Taille APK (arm64 seul) | ≤ 45 Mo |
| Cold start | ≤ 1,2 s |

Mesure : `criterion` sur desktop pour les opérateurs, Perfetto/`dumpsys gfxinfo` sur appareil,
`bench/` reproductible en CI (seuils en régression > 10 % = échec).

---

## 7. Comparaison du résultat

### 7.1 Comparaison de rendu (automatique)

- **Corpus** : 20 documents de test — 12 synthétiques (dégradés, mires, aplats, texte, alpha,
  hautes fréquences) + 8 photos sous licence libre (Unsplash/Pexels, attribution conservée).
- **Recettes** : chaque scénario est un JSON `{doc, commands[], expected}` rejoué par le moteur.
- **Référence** : les sorties attendues sont produites par nos soins via l'application de référence
  sur Mac pour les opérateurs comparables, **et** archivées comme PNG dans `tests/golden/` (assets
  produits par nous, donc committables).
- **Métriques** : SSIM, ΔE00 (moyenne/p95/max), diff perceptuel (odiff), comparaison pixel-exacte
  pour la géométrie pure.
- **Seuils par classe d'opérateur** :

| Classe | SSIM min | ΔE00 moyen | ΔE00 max |
|---|---|---|---|
| Géométrie, masques, vecteurs | pixel-exact (0) | — | — |
| Réglages colorimétriques, LUT | 0,995 | ≤ 1,0 | ≤ 3,0 |
| Flous, distorsions, effets | 0,990 | ≤ 1,5 | ≤ 4,0 |
| Retouche, ML | 0,970 | ≤ 2,5 | ≤ 6,0 |

- Les écarts hors seuil génèrent un ticket avec image de diff et recette minimale de reproduction.

### 7.2 Comparaison d'interface

La cible étant Android/tactile, la comparaison est **structurelle**, pas pixel à pixel :

- couverture : chaque fonction de `FEATURES.md` a un point d'entrée UI atteignable en ≤ 3 gestes ;
- inventaire des contrôles : nom, plage, défaut, pas, unité — comparés à la fiche de spec ;
- captures de nos écrans vs captures de référence, comparées par **checklist** (présence, hiérarchie,
  densité d'information), avec revue visuelle notée ;
- test des 12 parcours (§7.4) chronométrés sur les deux apps : ratio de temps ≤ 1,5× sur mobile.

### 7.3 Comparaison de performance

Comparaison directe Mac↔Android peu significative : on compare (a) le **coût algorithmique**
(ms/mégapixel sur desktop, même machine, mêmes opérateurs) et (b) les **cibles absolues mobiles** (§6).
Les chiffres sont consignés dans `docs/benchmarks/` à chaque jalon.

### 7.4 Les 12 parcours canoniques

1. Ouvrir une photo, la recadrer, l'exporter en JPEG.
2. Détourer un sujet et le placer sur un fond uni.
3. Corriger l'exposition et la balance des blancs d'une photo RAW/JPEG.
4. Appliquer une courbe en S sur un calque de réglage masqué.
5. Composer un visuel 3 calques avec ombre portée et mode de fusion.
6. Détacher un objet par réparation (suppression d'un passant).
7. Détacher un objet par clone.
8. Détourer des cheveux avec raffinement du masque.
9. Créer une affiche : fond dégradé, formes vectorielles, texte sur tracé.
10. Détourer un objet, l'agrandir ×2 (super-résolution), l'exporter.
11. Dupliquer un document, aplatir, redimensionner pour le web, partager.
12. Annuler/rétablir 30 opérations et retrouver l'état exact (test de non-régression d'historique).

---

## 8. Organisation du travail

- **Branches** : `main` protégée, une branche par jalon (`m0-cadrage`, `m1-squelette`, …),
  commits conventionnels (`feat(render): …`), PR obligatoire même en solo (revue assistée).
- **CI** (à partir de M0) : `fmt`, `clippy`, `test`, `deny`, build Android, goldens, bench seuil.
- **ADR** : toute décision structurante dans `docs/adr/NNNN-*.md` (5 fondateurs en Phase 0).
- **Fiches de spec** : une par opérateur, source citée, critères d'acceptation.
- **Revue hebdomadaire de parité** : `docs/PARITY.md` régénéré, écarts priorisés.

### ADR fondateurs à écrire en Phase 0

| ADR | Sujet | Recommandation initiale |
|---|---|---|
| 0001 | Pont Rust↔Flutter | `flutter_rust_bridge` v2 (génération, streams, erreurs typées) |
| 0002 | Stratégie de rendu | CPU déterministe = vérité ; GPU (wgpu) = viewport, à partir de M8 |
| 0003 | Modèle couleur | linéaire f32 prémultiplié, ICC via `lcms2`, P3 sur Android récent |
| 0004 | Format natif | conteneur ZIP + manifeste JSON versionné (`.imgn`), jamais `.pxd` |
| 0005 | ML | ONNX Runtime Mobile, modèles < 30 Mo, licence permissive, téléchargement optionnel |

---

## 9. Calendrier récapitulatif

| Jalon | Durée | Cumul |
|---|---|---|
| Phase 0 — Cadrage | 1,5–2 sem | 2 |
| M1 — Squelette | 2–3 sem | 5 |
| M2 — Document & composition | 3–4 sem | 9 |
| M3 — Outils de base | 3–4 sem | 13 |
| M4 — Couleur | 3–4 sem | 17 |
| M5 — I/O | 2–3 sem | 20 |
| M6 — Vecteur & texte | 4–5 sem | 25 |
| M7 — Retouche assistée | 3–4 sem | 29 |
| M8 — Parité & perf | 3–4 sem | 33 |
| **v1 Android** | | **~7–8 mois solo** |
| M9 — macOS | 4–6 sem | ~9 mois |

Avec deux développeurs (un cœur Rust, un Flutter), M4/M6 et M3/M5 peuvent se chevaucher : gain
estimé de 20 à 25 %.

---

## 10. Risques

| Risque | P | I | Mitigation |
|---|---|---|---|
| Explosion du périmètre (« tout Pixelmator ») | Forte | Fort | Matrice gelée à G0 ; tout ajout passe par un arbitrage explicite |
| Qualité de rendu texte/vecteur | Moyenne | Fort | Choix précoce de la pile (`cosmic-text`, `swash`, `lyon`), corpus de 20 polices testé dès M6 |
| Performance Android (composition 12 MP) | Moyenne | Fort | Tuiles + dirty-rect dès M2, budget mesuré en CI, GPU en secours à M8 |
| Gestion couleur incohérente | Moyenne | Moyen | Un seul moteur (Rust), goldens ΔE00, pas de conversion dans Flutter |
| Modèles ML (taille, licence, perf) | Forte | Moyen | Modèles optionnels, ONNX quantifié, fallback algorithmique classique |
| RAW multimodal | Forte | Faible | Adaptateur `rawler`/LibRaw isolé derrière un port, hors chemin critique |
| Latence du pont FFI | Moyenne | Moyen | API par commandes + event coalescing 60 Hz, pas d'appel par pixel |
| Clean-room / marque | Moyenne | Fort | Protocole strict, nommage propre, revue juridique avant publication |
| Dépendance à l'app de référence pour les goldens | Moyenne | Moyen | Corpus et recettes versionnés, goldens committés, référence non requise en CI |

---

## 11. Décisions ouvertes (à arbitrer avant G0)

| # | Question | Impact |
|---|---|---|
| D1 | **Clone fidèle** (parité UX proche de macOS) ou **réinterprétation mobile-first** ? | Détermine toute la Phase 0.4 et l'effort UI |
| D2 | Périmètre exact du MVP : je propose les parcours 1–5 + 12, soit ~45 fonctions | Détermine M1–M5 |
| D3 | Nom définitif, licence (privé / open source) et politique de marque | Juridique, communication |
| D4 | Équipe et disponibilité réelle (solo, duo, temps partiel) | Calendrier §9 |
| D5 | Modèles ML : tiers sous licence permissive ou entraînement propre ? | Coût, taille APK, qualité |
| D6 | Appareil(s) de référence et API minimale (proposition : API 31, tablette 2023+) | Budget de performance §6 |

---

## 12. Arborescence cible du dépôt

```
.
├── README.md
├── core/                       # workspace Rust (cœur hexagonal)
│   ├── Cargo.toml
│   ├── rust-toolchain.toml
│   ├── imagin-core/            # domaine pur
│   ├── imagin-app/             # cas d'usage + ports
│   ├── imagin-render-cpu/
│   ├── imagin-render-gpu/
│   ├── imagin-io/
│   ├── imagin-color/
│   ├── imagin-ml/
│   ├── imagin-ffi/
│   ├── imagin-bench/
│   └── tests/golden/           # corpus + attendus (assets produits par nous)
├── ui/                         # application Flutter (Android d'abord)
│   ├── pubspec.yaml
│   ├── lib/{core,features,ui}/
│   ├── android/
│   └── test/
├── docs/
│   ├── PLAN.md                 # ce document
│   ├── ARCHITECTURE.md
│   ├── FEATURES.md
│   ├── PARITY.md               # généré
│   ├── analysis/               # sources, fiches de spec, écrans
│   ├── adr/
│   ├── clean-room/PROTOCOL.md
│   └── reference/CAPTURE.md
├── tools/
│   ├── refcap.mjs              # collecte des captures
│   └── compare/                # diff d'images, rapports
└── reference/                  # gitignored
```
