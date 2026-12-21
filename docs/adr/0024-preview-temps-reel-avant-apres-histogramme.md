# ADR-0024 — Aperçu temps réel des réglages, avant/après, histogramme et presets

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, rendu et UI
- **Jalon** : M5

## Contexte

M5 doit rendre les réglages manipulables au doigt avec un retour immédiat (DoD : « sliders à
30 fps en preview », `docs/PLAN.md` §5 et §6 cible « slider de réglage (preview écran) ≥ 30
fps », « application d'un réglage pleine résolution 12 MP ≤ 300 ms »), offrir une comparaison
avant/après (`ADJ-15`), un histogramme 256 classes (`ADJ-18`), des presets propres
(`ADJ-13`) et le copier/coller de réglages (`ADJ-14`). Le catalogue UI décrit les contrôles,
plages et défauts des 18 réglages ; la session Rust possède déjà `ControlStore`, une file de
commandes FIFO et un acteur unique qui produit les frames du viewport (ADR-0016, ADR-0018).

Trois problèmes concrets apparaissent en M5 :

1. **Invalidation du rendu** : modifier un contrôle de réglage doit invalider la frame, mais
   un réglage peut affecter n'importe quel pixel (il n'a pas de rectangle sale local comme un
   trait de pinceau). En M4, `SetNumber`/`SetChoice` marquent le document sale sans
   incrémenter nécessairement la révision de rendu ; le viewport peut aussi être demandé à
   chaque frappe de glissement, ou trop rarement.
2. **Avant/après et double application** : en M4, le canevas Flutter enveloppe l'image dans un
   `ColorFiltered` dérivé de `Preview` (quatre paramètres). Dès que la frame Rust contient les
   réglages réels (ADR-0023), ce filtre Dart appliquerait une seconde fois une approximation
   des réglages. La comparaison avant/après exige un état de session contournant les réglages,
   pas une duplication de calcul côté Dart.
3. **Histogramme, presets et atomicité** : l'histogramme doit refléter l'image composée réelle
   sans être recalculé à chaque commande ni transporté dans chaque instantané ; un preset ou un
   collage de réglages doit appliquer un réglage **et** ses valeurs de contrôles en une seule
   entrée d'historique, sans aller-retour brouillon → instance appliquée.

## Options

### Invalidation et aperçu temps réel

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Dirty-rect par tuile potentiellement affectée | moins de tuiles recalculées | un réglage peut toucher toute l'image (et les opérations spatiales ont un rayon) ; calcul des tuiles affectées complexe et faux si le réglage change d'ordre | moyen (oublis de tuiles) |
| B — À chaque modification d'un contrôle : `render_revision += 1` + dirty plein canevas, anti-rebond Flutter ~16 ms sur les demandes de frame | simple, correct, une seule source de vérité, couvre tous les réglages et calques | toute la frame est recomposée à chaque lot de mutations ; coût borné par le viewport écran et le cache de tuiles | faible |
| C — Anti-rebond 90 ms (pan/zoom) aussi pour les sliders | moins d'appels | feedback visuel trop lent pour viser 30 fps | fonctionnel |
| D — Filtre Dart immédiat superposé à la frame Rust | zéro latence perçue | double implémentation, divergence avec le rendu final, double application | élevé |
| E — Rendu GPU dédié aux sliders | très rapide | hors jalon M5 (M9), double chemin de calcul | hors périmètre |

### Avant/après

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Bascule locale Dart (masquer le filtre ou afficher une copie) | trivial | ne montre pas le vrai avant (sans réglages) si la frame Rust les contient ; deux chemins | élevé |
| B — `previewBypass` dans `SessionState`, exposé dans l'instantané et par FFI, le compositeur ignore les calques de réglage quand il est vrai | un seul chemin de rendu, exact, réversible sans historique, même traitement en preview et export | une recomposition (plein canevas) à chaque bascule | faible |

### Histogramme

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Dans chaque instantané | toujours disponible | coût de calcul permanent, instantané alourdi (4 × 256 entiers) | élevé |
| B — Calcul à la demande par l'acteur à partir de la frame rendue, réponse dédiée | coût nul hors panneau ouvert, résultat exact sur l'image composée, pas de sérialisation dans les événements | latence d'un rendu complet au premier appel ; résultat à invalider quand la frame change | faible |
| C — Calcul en Dart sur l'image décodée de la frame | pas de commande Rust | calcul d'image en Dart interdit (ADR-0008/0018), accès aux pixels de `ui.Image` coûteux et asynchrone | moyen |

### Presets et copier/coller

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — `ApplyAdjustment` puis N `SetNumber`/`SetChoice` | réutilise l'existant | N entrées d'historique ou état intermédiaire visible, ordre non atomique, curseurs qui sautent | moyen |
| B — Commande `ApplyAdjustmentWithControls` (info + dérogations initiales) appliquée atomiquement, une entrée d'historique | atomique, une seule entrée undo/redo, même chemin pour presets et collage, défauts d'abord puis dérogations | nouvelle commande et nouveau DTO FFI ; le contrat passe à 0.5.0 | faible |

## Décision

### Invalidation et anti-rebond du viewport

- Toute mutation d'un contrôle d'un réglage (`SetNumber`, `SetChoice`, `ResetOwner` sur un
  propriétaire `adj:<instance>`, contournement ou profil) met à jour `ControlStore`, incrémente
  `render_revision` et ajoute le rectangle plein document aux zones sales
  (`DirtyRegion` = `Rect::from_size(width, height)`). L'événement émis est `EventKind::Controls`
  (ou `Adjustments` pour l'ajout/retrait) et l'instantané porte la nouvelle révision et les
  contrôles à jour.
- Le dirty plein canevas est assumé en M5 : un calque de réglage peut affecter tous les pixels
  et les opérations spatiales ont un rayon ; le cache de tuiles et le parallélisme `rayon`
  absorbent le coût, la frame de viewport étant bornée à la taille de l'écran (2 048 px max).
- Côté Flutter, les demandes de frame déclenchées par un glissement de contrôle sont
  **anti-rebondies à ~16 ms** : une seule demande en vol, dernière valeur gagnante, la
  demande courante étant annulée/remplacée si un nouvel événement arrive ; ce délai vise
  **≥ 30 fps** en preview (budget §6). L'anti-rebond pan/zoom de M3 (90 ms) et le cas geste de
  pinceau (8 ms) restent inchangés ; relâcher le curseur déclenche une dernière demande sans
  attendre le délai.
- La preview viewport et le rendu final partagent le même moteur `pixelity-core::adjustments`
  (ADR-0023) : ce qui est affiché pendant le glissement est le même calcul que le rendu final,
  seule la résolution d'échantillonnage diffère.

### Avant/après par `previewBypass`

- `SessionState` porte un booléen `preview_bypass` (défaut `false`), exposé dans le snapshot
  (`preview_bypass`) et piloté par une commande typée `SetPreviewBypass(bool)` / FFI
  `setPreviewBypass`. La bascule n'est pas une édition documentaire : elle ne crée pas
  d'entrée d'historique, ne modifie ni les calques ni les contrôles, et n'est pas persistée
  dans le document.
- Lorsque `preview_bypass` est vrai, la construction du `DocModel` omet tous les opérateurs de
  calques de réglage (les calques restent présents, leur `adjustment` résolu vaut `None`) :
  le compositeur produit exactement l'image sans réglages. Toute bascule incrémente
  `render_revision` et marque le plein canevas sale pour forcer une nouvelle frame. Désactiver
  le contournement restaure les réglages exacts ; le comportement est identique en preview et
  en export si l'export demande l'état courant.
- Côté Flutter, le bouton avant/après bascule ce booléen (appui maintenu ou prévisualisation
  avant) ; il ne calcule ni ne filtre aucun pixel.

### Suppression de la double application Dart

- Lorsqu'une frame Rust est affichée (`canvasFrame != null`, session adossée au cœur), le
  canevas ne l'enveloppe **plus** dans `ColorFiltered`/`_filter(preview)` : la frame contient
  déjà les réglages, les couleurs et le profil. Le `CanvasPreview` Dart et son filtre ne
  servent plus qu'au double local `MockSession`/illustration procédurale lorsqu'aucune frame
  Rust n'est disponible (web, tests de capture, fallback).
- Aucun calcul d'image de réglage n'est ajouté en Dart : le canevas affiche la frame et gère
  les gestes/poignées. Les tests vérifient qu'une frame Rust non nulle n'est jamais filtrée
  par `ColorFilter` et que la bascule avant/après ne change que `previewBypass` → frame.

### Histogramme 256 classes à la demande

- `pixelity_core::histogram` fournit `Histogram { red, green, blue, luma: [u32; 256] }` et
  `compute(pixels: &[u8])` sur des pixels RGBA8 sRGB droits ; les pixels d'alpha nul sont
  ignorés, les canaux R/V/B sont comptés directement et la luminance est
  `round(0,2126·R + 0,7152·V + 0,0722·B)` sur les valeurs encodées 8 bits (classes 0..255).
  Une image vide ou entièrement transparente donne quatre tableaux nuls.
- Le calcul n'est **pas** dans l'instantané ni recalculé à chaque commande : l'acteur traite une
  requête dédiée (`ComputeHistogram` / `computeHistogram` FFI asynchrone) en composant la frame
  courante du document à l'échelle 1:1 (même `compose_document`/cache que le rendu final, pas
  la fenêtre de viewport) puis en appelant `histogram::compute`. La réponse porte les quatre
  tableaux de 256 entiers ; la mémoire de la frame temporaire est libérée après le calcul.
- Flutter demande l'histogramme quand le panneau est visible et que la révision de rendu a
  changé depuis le dernier calcul, avec anti-rebond ; il ne le demande pas à chaque
  échantillon de glissement. Un résultat obsolète (révision antérieure) est ignoré côté UI.

### Presets, copier/coller et commande atomique

- Les **presets** sont des jeux de valeurs de contrôles définis par nous, portés par les
  descripteurs UI (`AdjustmentSpec`, catalogue interne) — aucun preset ni asset n'est repris
  de l'application de référence. Un preset cible un `id` de réglage et fournit des nombres et
  des choix ; les contrôles absents prennent les défauts du descripteur.
- Le **copier** d'un réglage lit les contrôles du propriétaire `adj:<instance>` (valeurs
  explicites ou effectives résolues depuis le descripteur) et les place dans un presse-papiers
  propre (mémoire de session/UI). Le **coller** et l'application d'un preset créent une
  nouvelle instance via la commande unique
  `SessionCommand::ApplyAdjustmentWithControls { info, numbers, choices }` (miroir FFI
  `applyAdjustmentWithControls`, DTO plat de listes de dérogations).
- La session résout d'abord les défauts du descripteur, écrit les dérogations sous le
  propriétaire `adj:<nouvel_instance>`, ajoute le calque `Réglage — <nom>` lié à l'instance,
  puis pousse **une seule entrée d'historique** (`Réglage — <nom>`). Annuler retire le calque,
  l'instance et ses contrôles d'un seul coup ; rétablir restaure l'ensemble à l'identique.
  Une valeur hors plage est bornée et un contrôle inconnu est ignoré sans créer d'entrée
  partielle.
- `ApplyAdjustment` (sans contrôles) reste disponible pour l'ajout d'un réglage aux défauts ;
  les deux commandes partagent la même construction de calque et d'entrée d'historique.

### Contrat FFI 0.5.0

- `API_VERSION` passe de `0.4.1` à **`0.5.0`** : nouvelles méthodes typées
  `applyAdjustmentWithControls`, `setPreviewBypass`, `setDocumentProfile` (ADR-0022),
  `computeHistogram` ; le snapshot gagne le profil du document, `preview_bypass` et les
  contrôles/métadonnées M5 nécessaires ; le DTO d'histogramme (`HistogramDataDto` : quatre
  listes de 256 `u32`) et les DTO de dérogations sont plats.
- Les liaisons Dart générées par `flutter_rust_bridge` sont régénérées et le garde-fou de
  version refuse un binaire natif ou un Dart divergent. `MockSession` implémente la même
  surface (historique atomique, `previewBypass`, profil, histogramme déterministe) pour les
  tests et les captures sans Rust.

## Conséquences

- Positives :
  - un seul chemin de rendu : preview, rendu final et avant/après sont cohérents par
    construction ;
  - feedback temps réel borné par l'anti-rebond ~16 ms et la taille écran, avec une
    invalidation simple et difficile à prendre en défaut ;
  - `previewBypass` exact et non destructif, sans entrée d'historique parasite ;
  - histogramme exact sur l'image composée, coût nul quand le panneau est fermé, pas de
    gonflement des instantanés ;
  - presets et copier/coller atomiques, une seule entrée undo/redo, cohérents avec
    `ControlStore` et les descripteurs ;
  - suppression d'une duplication Dart qui aurait divergé du rendu Rust.
- Négatives / dette assumée :
  - chaque mouvement de curseur invalide tout le canevas et recompose toutes les tuiles du
    viewport ; le cache par tuile est peu utile pendant un glissement (toute la frame change),
    seule la borne écran et le parallélisme contiennent le coût ;
  - l'histogramme demande un rendu document complet à la demande ; sur 12 MP, le premier calcul
    peut coûter plusieurs centaines de millisecondes et est donc débouncé/évité pendant les
    glissements ;
  - le résultat d'histogramme n'est pas temps réel pendant un glissement (mise à jour au repos
    ou à faible cadence), choix assumé ;
  - `previewBypass` ne contourne que les réglages : le profil, le recadrage, les transformations
    et la peinture restent visibles (c'est l'image avant réglages, pas un document vierge) ;
  - le bump FFI 0.5.0 impose une régénération et une vérification de version synchronisée ;
  - le double filtre Dart est retiré du chemin Rust mais conservé pour le fallback
    `MockSession`, avec un risque de divergence limité aux captures/tests locaux.
- Impacts :
  - `pixelity-core` : `histogram`, `adjustments`, `tree` (omission des opérateurs si bypass) ;
  - `pixelity-app` : `SessionState` (`render_revision`, dirty plein canevas, `preview_bypass`,
    commandes atomiques), `SessionActor` (requête d'histogramme à la demande) ;
  - `pixelity-ffi` : `API_VERSION` 0.5.0, nouvelles méthodes/DTO, snapshot enrichi ;
  - Flutter : anti-rebond 16 ms, canevas sans `ColorFiltered` sur frame Rust, bouton
    avant/après, panneau histogramme, presets et copier/coller pilotés par descripteurs ;
  - tests : invalidation et révision, anti-rebond/reciproque frame, avant/après exact,
    histogramme (alpha nul, mires, bornes), atomicité preset/undo, parité `MockSession`/FFI,
    performance slider ≥ 30 fps et 12 MP ≤ 300 ms.
- Licence : aucune nouvelle dépendance tierce pour ces mécanismes (hors `lcms2` déjà cité en
  ADR-0022).

## Réversibilité

Coût **faible**. Les décisions sont localisées :

- l'anti-rebond est une constante Flutter (~16 ms) ; on peut la réduire ou la rendre adaptative
  si le coût Rust le permet ;
- l'invalidation plein canevas peut devenir un dirty-rect par tuiles potentiellement affectées
  ou un cache d'opérateurs si les profils de performance l'exigent, sans changer les commandes ;
- `previewBypass` est un booléen d'état/instantané isolé ; le retirer ne touche pas aux calques
  ni à l'historique ;
- l'histogramme peut passer à un calcul incrémental ou sur la frame de viewport si le coût
  plein document devient critique, la commande et le DTO restant compatibles ;
- la commande atomique `ApplyAdjustmentWithControls` peut être réutilisée pour les presets
  d'effets/styles des jalons suivants ; un retour à `ApplyAdjustment` + contrôles reste possible
  au prix de la perte d'atomicité d'historique.

Conditions de révision : preview sous 30 fps sur tablette cible, coût de recomposition plein
canevas supérieur au budget, latence d'histogramme gênante, ou arrivée d'un rendu GPU (M9) qui
reprend l'invalidation et l'avant/après côté passes GPU.

## Références

- `docs/PLAN.md` §5 (M5), §6 (budgets : slider ≥ 30 fps, 12 MP ≤ 300 ms), §7.1
- `docs/FEATURES.md` `ADJ-13`, `ADJ-14`, `ADJ-15`, `ADJ-18`, `UI-04`, `UI-06`
- `docs/ARCHITECTURE.md` §5 (acteur, canal FIFO, anti-rebond), §6 (contrat FFI), §7, §9
- `ui/lib/domain/catalog.dart` (descripteurs, contrôles, défauts, presets propres)
- `docs/analysis/specs/M5/` (fiches `ADJ-13` à `ADJ-15`, `ADJ-18`)
- ADR-0001 (pont FFI), ADR-0007 (tuiles et cache), ADR-0016 (acteur de session),
  ADR-0017 (historique), ADR-0018 (modèle de rendu dérivé), ADR-0022 (couleur et profils),
  ADR-0023 (moteur de réglages)
- `docs/clean-room/JOURNAL-M5.md`
