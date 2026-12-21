# Pixelity — Plan directeur

| | |
|---|---|
| Version | 0.1 |
| Date | 2026-12-15 |
| Référence fonctionnelle | Pixelmator Pro pour macOS 26 (guide utilisateur Apple v5.0, `support.apple.com/guide/pixelmator-pro`) |
| Cibles | Android (prioritaire) puis macOS |
| Stack | Rust (cœur hexagonal) + Flutter (UI) |
| Organisation | développement mené par agents IA, revue humaine aux portes de jalon |
| Décisions de cadrage | D1 réinterprétation mobile-first à **parité fonctionnelle totale** · D2 **interface complète d'abord** · D4 agents IA |

---

## 0. Décisions de cadrage (2026-12-14)

| # | Décision | Conséquence |
|---|---|---|
| D1 | **Réinterprétation mobile-first** : ergonomie tactile propre, mais **toutes** les fonctionnalités visées (sauf dépendances verrouillées à une plateforme Apple) | La matrice `FEATURES.md` devient un plan de couverture : `MVP/V1/V2` expriment un **ordre d'implémentation**, pas un abandon. `HORS` ne contient que l'impossible ou l'illégal. |
| D2 | **Interface complète en premier** | M1 livre l'UI intégrale alimentée par une session locale ; le cœur Rust se branche ensuite derrière le contrat existant, sans réécriture d'écran. |
| D3 | Nom, licence, politique de marque | encore ouvert (§11) |
| D4 | Développement par **agents IA** | Le calendrier n'est plus une contrainte humaine : la priorité est la séquentialité logique et la qualité des portes de sortie. |

---

## 1. Objectif et non-objectifs

### 1.1 Objectif

Produire un éditeur d'images par calques **crédible pour un usage professionnel**, qui atteint la
**parité fonctionnelle** avec Pixelmator Pro — l'intégralité des capacités listées dans `FEATURES.md`
hors dépendances verrouillées — avec une UX **réinterprétée pour le tactile** et Android, pas une
copie pixel à pixel de l'interface macOS.

« Parité de capacités » = pour chaque fonction retenue, même intention, même résultat perceptuel,
mêmes garde-fous (non destructif, précision, performance).

### 1.2 Non-objectifs (définitifs)

- Cloner l'apparence macOS/iPadOS (chrome, icônes, animations signature) : interdit par le protocole clean-room.
- Lire/écrire le format propriétaire `.pxd`, ou copier un format non documenté.
- Synchronisation cloud inter-appareils, extension Photos, Universal Control : liés à l'écosystème Apple.
- IA générative (texte→image) : dépendance externe, hors périmètre.
- Calques vidéo, catalogue de 750 RAW : dépendances lourdes, à réévaluer après la v1.
- Intégration de modèles IA locaux (ONNX) : reportée à une étape facultative ultérieure (M11), sans
  dépendance obligatoire du cœur de l'application.

Tout le reste — y compris warp, ML local (M11 facultative), vecteur, texte sur tracé, PSD, LUT,
impression — est **dans le périmètre cible**, réparti en jalons.

### 1.3 Critère de réussite v1

Les douze parcours canoniques (§7.4) réalisables de bout en bout sur une tablette Android de milieu de
gamme, **toutes les fonctions hors `HORS` validées dans `docs/PARITY.md`**, rendu conforme au protocole
de comparaison (§7.1) et budget de performance respecté (§6).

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

> **Ordre retenu (D2)** : l'interface complète d'abord, alimentée par une session locale
> (`MockSession`) au contrat identique à celui du futur pont FFI. Le cœur Rust se branche ensuite
> derrière cette interface, jalon par jalon, sans réécrire les écrans.

### M1 — Interface complète (2–3 sem) — **livré**

- Application Flutter `ui/` : écran Documents (récents, nouveau document), éditeur, préférences.
- **Panneaux flottants en verre** au-dessus d'un canevas plein cadre : calques à gauche, inspecteur
  et rail d'outils à droite ; en-tête bord à bord (barre d'état + document) ; **panneau flottant unique à droite** (outils,
  calques, réglages, effets, couleur, historique, bibliothèque, plus) à gauche du rail ; zoom
  dynamique dans l'en-tête ; pas de panneau à gauche ni de dock (ADR-0009 à ADR-0015).
- Canevas : zoom/pan, règles, grille, repères, poignées de transformation, filtre de prévisualisation.
- 30 outils avec barre contextuelle générée par descripteurs (sélection, peinture, retouche,
  vecteur, texte, vue).
- Panneaux : calques (27 modes de fusion, masques, groupes), 18 réglages, 31 effets, couleur
  (roue, harmonies, nuancier), historique, bibliothèque de pinceaux et formes.
- Export (8 formats, qualité, échelle, profil, métadonnées), propriétés du document, espaces de travail.
- Contrat `PixelitySession` figé ; `MockSession` en mémoire ; tests de fumée et captures de référence.
- **DoD** : `flutter analyze` sans avertissement, tests verts, toutes les fonctions de `FEATURES.md`
  ont un point d'entrée UI atteignable, captures générées dans `docs/screenshots/`.

### M2 — Squelette Rust et pont FFI (2–3 sem) — **livré**

- Workspace Cargo, crates vides mais compilantes, `cargo deny`, `clippy -D warnings`, `rustfmt`.
- Pont `flutter_rust_bridge` v2 : commande, flux d'événements, erreurs typées.
- `PixelitySession` implémenté par l'adaptateur FFI ; `MockSession` conservé comme double de test.
- CI : build Android arm64 + x86_64, tests Rust, `flutter analyze`, tests Flutter.
- **DoD** : APK debug installable, latence de commande < 16 ms, aucune régression UI.

### M3 — Cœur document et composition (3–4 sem) — **livré**

- Modèle de document immuable/COW, arbre de calques, groupes, propriétés.
- Tuiles 256×256, cache LRU, budget mémoire, dirty-rect.
- Composition CPU déterministe : 27 modes de fusion documentés, alpha prémultiplié linéaire.
- Historique par commandes réversibles, coalescence des gestes, undo/redo journalisé.
- Rendu de référence + premiers goldens (SSIM/ΔE00).
- **DoD** : 8 calques 12 MP composites en < 120 ms, goldens verts, undo sans fuite mémoire.

### M4 — Outils de base (3–4 sem) — **livré**

- Sélections : rectangle, ellipse, lasso, polygone, baguette magique, inversion, feather, grow/shrink.
- Pinceau/gomme : espacement, dureté, opacité, flux, pression et inclinaison stylet, stabilisation.
- Recadrage/redressement, transformation libre (déplacer, échelle, rotation, flip).
- **DoD** : trait continu à 120 Hz, input-to-photon < 50 ms, recadrage non destructif réversible.

### M5 — Couleur et réglages (3–4 sem) — **livré**

- Espace de travail linéaire, profils ICC (sRGB, Display P3, Adobe RGB), conversion via `lcms2`.
- Les 24 réglages de l'interface, calques de réglage, presets, avant/après.
- **DoD** : ΔE00 moyen ≤ 1.0 et max ≤ 3.0 sur le corpus ; sliders à 30 fps en preview.
- Rapport : [`docs/M5.md`](M5.md) (18 réglages du catalogue couverts ; écart de comptage avec « 24 » documenté).

### M6 — I/O et persistance (2–3 sem) — **livré**

- Décodage JPEG/PNG/WebP/TIFF/HEIC, EXIF, orientation, ICC ; RAW optionnel.
- Format natif `.imgn` (conteneur ZIP versionné), export, partage Android (SAF, `ShareSheet`).
- Autosave et reprise après crash (journal WAL).
- **DoD** : aller-retour sans perte, ouverture 12 MP < 1,5 s, export 12 MP < 800 ms.
- Rapport : [`docs/M6.md`](M6.md) (import/export réels, `.imgn`, WAL/autosave, SAF/partage ; limites et mesures hôte détaillées).

### M7 — Vecteur et texte (4–5 sem) — **livré**

- Formes, plume, plume libre, édition de nœuds, opérations booléennes, texte sur tracé.
- Texte : façonnage (`cosmic-text`/`swash`), styles, alignement, ligatures, conversion en contour.
- Styles de calque : contour, ombres, remplissage, dégradés.
- **DoD** : rendu texte à ±1 px sur 20 polices libres, édition de nœuds à 60 fps.
- Rapport : [`docs/M7.md`](M7.md) (formes/plume/plume libre/nœuds/booléennes, texte sur tracé et 20 polices OFL, styles non destructifs, `.imgn` additif, pont FFI 0.7.0 ; DoD ±1 px et 60 fps non mesurés par benchmark/golden dédié — limites et tests détaillés).

### M8 — Retouche assistée (3–4 sem)

- Réparation/clone (PatchMatch), brosses lumière/ombre/netteté/saturation, estompe, warp.
- Débruitage, débandage, redressement et recadrage automatiques, détourage et super-résolution par
  algorithmes classiques déterministes (sans modèle IA).
- **DoD** : opérations < 2 s sur 12 MP, qualité validée par goldens, aucune dépendance ML obligatoire.

### M9 — Parité, performance, finition (3–4 sem)

- `docs/PARITY.md` généré ; chasse aux écarts ; rendu GPU (wgpu/Vulkan) et chemin zéro-copie.
- Accessibilité, FR/EN, tablette, mode paysage.
- **DoD** : 100 % des fonctions hors `HORS` validées, budget §6 tenu, 0 crash sur 8 h.

### M10 — macOS (après v1)

- Backend wgpu Metal, multi-documents, menus, raccourcis, drag & drop, presse-papiers.
- Réutilisation intégrale du cœur ; volets redimensionnables.

### M11 — Intégration IA locale (facultative, après v1)

- Modèles locaux optionnels pour le débruitage, le détourage/segmentation, la super-résolution et
  l'amélioration automatique ; ONNX Runtime Mobile derrière le port `pixelity-ml`.
- **DoD** : modèles < 30 Mo, inférence < 2 s sur 12 MP, licences compatibles, téléchargement
  optionnel et repli intégral sur les algorithmes classiques de M8 quand aucun modèle n'est installé.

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
| 0005 | ML (M11 facultative) | ONNX Runtime Mobile, modèles < 30 Mo, licence permissive, téléchargement optionnel |

---

## 9. Calendrier récapitulatif

Les durées restent des **repères d'effort**, pas des engagements : le développement est mené par agents,
en séquence, avec revue aux portes de jalon.

| Jalon | Effort indicatif | Cumul | État |
|---|---|---|---|
| Phase 0 — Cadrage | 1,5–2 sem | 2 | ✅ |
| M1 — Interface complète | 2–3 sem | 5 | ✅ |
| M2 — Squelette Rust + pont FFI | 2–3 sem | 8 | ✅ |
| M3 — Document & composition | 3–4 sem | 12 | ✅ |
| M4 — Outils de base | 3–4 sem | 16 | ✅ |
| M5 — Couleur | 3–4 sem | 20 | ✅ |
| M6 — I/O | 2–3 sem | 23 | ✅ |
| M7 — Vecteur & texte | 4–5 sem | 28 | ✅ |
| M8 — Retouche assistée | 3–4 sem | 32 | ⬜ |
| M9 — Parité & perf | 3–4 sem | 36 | ⬜ |
| **v1 Android** | | **~8–9 mois** | |
| M10 — macOS | 4–6 sem | ~10 mois | ⬜ |
| M11 — Intégration IA locale | facultatif, hors chemin critique | — | 🔵 ultérieur |

---

## 10. Risques

| Risque | P | I | Mitigation |
|---|---|---|---|
| Explosion du périmètre (« tout Pixelmator ») | Forte | Fort | Matrice gelée à G0 ; tout ajout passe par un arbitrage explicite |
| Qualité de rendu texte/vecteur | Moyenne | Fort | Choix précoce de la pile (`cosmic-text`, `swash`, `lyon`), corpus de 20 polices testé dès M7 |
| Performance Android (composition 12 MP) | Moyenne | Fort | Tuiles + dirty-rect dès M3, budget mesuré en CI, GPU en secours à M9 |
| Gestion couleur incohérente | Moyenne | Moyen | Un seul moteur (Rust), goldens ΔE00, pas de conversion dans Flutter |
| Modèles ML (taille, licence, perf) | Forte | Moyen | Reportés à M11 facultative ; modèles optionnels, ONNX quantifié, fallback algorithmique classique M8 |
| RAW multimodal | Forte | Faible | Adaptateur `rawler`/LibRaw isolé derrière un port, hors chemin critique |
| Latence du pont FFI | Moyenne | Moyen | API par commandes + event coalescing 60 Hz, pas d'appel par pixel |
| Clean-room / marque | Moyenne | Fort | Protocole strict, nommage propre, revue juridique avant publication |
| Dépendance à l'app de référence pour les goldens | Moyenne | Moyen | Corpus et recettes versionnés, goldens committés, référence non requise en CI |

---

## 11. Décisions

### Tranchées

| # | Décision |
|---|---|
| D1 | Réinterprétation mobile-first, **parité fonctionnelle totale** (hors `HORS`) |
| D2 | **Interface complète d'abord** (M1), cœur branché ensuite derrière le contrat |
| D4 | Développement assuré par **agents IA**, revue humaine aux portes |

### Ouvertes

| # | Question | Impact | Échéance |
|---|---|---|---|
| D3 | Nom définitif, licence (privé / open source) et politique de marque | Juridique, communication | avant publication |
| D5 | Modèles ML (M11 facultative) : tiers sous licence permissive ou entraînement propre ? | Taille APK, qualité, coût | avant M11 |
| D6 | Appareil(s) de référence et API minimale (proposition : API 31, tablette 2023+) | Budget de performance §6 | avant M4 (mesures) |

---

## 12. Arborescence cible du dépôt

```
.
├── README.md
├── core/                       # workspace Rust (cœur hexagonal)
│   ├── Cargo.toml
│   ├── rust-toolchain.toml
│   ├── pixelity-core/            # domaine pur
│   ├── pixelity-app/             # cas d'usage + ports
│   ├── pixelity-render-cpu/
│   ├── pixelity-render-gpu/
│   ├── pixelity-io/
│   ├── pixelity-color/
│   ├── pixelity-ml/
│   ├── pixelity-ffi/
│   ├── pixelity-bench/
│   └── tests/golden/           # corpus + attendus (assets produits par nous)
├── ui/                         # application Flutter (Android d'abord)
│   ├── pubspec.yaml
│   ├── assets/fonts/           # Inter (OFL) — rendu identique Android/macOS
│   ├── lib/{core,domain,data,features}/
│   ├── android/
│   └── test/                   # tests de fumée + captures
├── docs/
│   ├── PLAN.md                 # ce document
│   ├── ARCHITECTURE.md
│   ├── FEATURES.md
│   ├── PARITY.md               # généré
│   ├── analysis/               # sources, fiches de spec, écrans
│   ├── screenshots/            # rendus de notre UI (versionnés)
│   ├── adr/
│   ├── clean-room/PROTOCOL.md
│   └── reference/CAPTURE.md
├── tools/
│   ├── refcap.mjs              # collecte des captures
│   └── compare/                # diff d'images, rapports
└── reference/                  # gitignored
```
