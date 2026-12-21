# ADR-0020 — Moteur de pinceau pur, accumulation par trait et transactions

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur et UI
- **Jalon** : M4

## Contexte

M3 a livré les tuiles COW, la composition linéaire prémultipliée et l'historique par
instantanés coalescés, mais pas encore d'édition pixel (`docs/M3.md` §7). M4 doit livrer le
pinceau et la gomme avec taille, dureté, opacité plafond du trait, flux par touche, espacement,
pression, inclinaison stylet, stabilisation et mode de fusion, ainsi que le clipping par la
sélection active.

Contraintes :

- DoD M4 : trait continu à 120 Hz, input-to-photon ≤ 50 ms ; budget §6 : pinceau 2048² à
  60 fps, commande < 16 ms ;
- une seule entrée d'historique par geste (`docs/PLAN.md` §5 M4, ADR-0017) ;
- déterminisme et pureté du cœur (`pixelity_core` sans OS, sans horloge, sans GPU) pour les
  goldens et la testabilité ;
- mémoire bornée : ne pas dupliquer une image 12 MP par trait ou par touche ;
- Android : stylet S-Pen/USI (pression, inclinaison), doigt/souris en repli (PLT-03) ;
- la sélection active limite la peinture et la gomme (ADR-0019).

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Appliquer chaque touche directement sur les tuiles du calque | simple conceptuellement | clone une tuile COW par touche ou rafale ; superposition d'opacité incontrôlée dans un trait ; historique difficile à coalescer proprement | moyen à élevé |
| B — Tampon flottant pleine image par trait | calcul uniforme | 192 Mio par calque 12 MP, copies mémoire, latence | budget dépassé |
| C — `PaintStroke` à base immuable + grille accumulée creuse, commit par tuiles sales | COW par tuile, opacité plafonnée, résultat indépendant du découpage des lots, une entrée d'historique | mémoire de travail proportionnelle aux tuiles touchées ; code de composition dédié | faible |
| D — Aperçu uniquement en overlay GPU/Flutter, application au relâchement | latence visuelle faible | divergence aperçu/final, duplication de la logique de rendu, mémoire | élevé |

## Décision

**Option C**, dans le module pur `pixelity_core::paint`.

1. **Types** :
   - `BrushSettings` : `size` (1..500 px, défaut 40 ; gomme 60), `hardness` (0..1, défaut 0,7 ;
     gomme 0,6), `opacity` (0..1, défaut 1), `flow` (0..1, défaut 0,8 ; gomme 1), `spacing`
     (fraction du diamètre, 0,01..2, défaut 0,08), `pressure_sensitivity` (0..1, défaut 0,6),
     `smoothing` (0..1, défaut 0,2 ; gomme 0,1), `tilt_sensitivity` (0..1, défaut 0,5 ; gomme
     0), `blend` (mode de fusion, défaut Normal, `Traversant` ramené à Normal) et `erase`
     (booléen). Les défauts présents dans le catalogue UI (`ui/lib/domain/catalog.dart`) sont
     repris tels quels ; `spacing`, `tilt_sensitivity` et les défauts propres à la gomme sont
     définis par nous et documentés dans les fiches PNT-01/PNT-02.
   - `PointerSample { x, y, pressure, tilt_x, tilt_y }` en coordonnées document ; pression
     absente/nulle/non finie = 1, sinon bornée à `[0,05 ; 1]`.
   - `PaintStroke` : base immuable (`Arc<TileGrid>` du calque au début du geste) + grille
     accumulée creuse par trait (tuiles `f32` par tuile 256² touchée).
2. **Chemin lissé et touches** :
   - stabilisation exponentielle `p ← p + α (q − p)`, `α = 1` si `smoothing = 0`, sinon
     `α = clamp(1 − 0,95 × smoothing, 0,05, 1)` ;
   - touches interpolées le long du chemin lissé à l'espacement
     `d = max(0,5 px, spacing × size)` avec report du reliquat entre segments ; une dernière
     touche est ajoutée en fin de geste si la position lissée diffère de la dernière touche de
     plus de 0,01 px ;
   - pression : `k_p = 1 − pressure_sensitivity × (1 − p)` module rayon et intensité ;
   - inclinaison : ellipse orientée par `atan2(tilt_y, tilt_x)`, demi-grand axe `R × e` dans la
     direction de l'inclinaison et demi-petit axe `R` perpendiculairement, avec
     `e = 1 + 1,5 × tilt_sensitivity × t` ;
   - profil radial : `1` pour `q ≤ hardness`, `1 − smoothstep((q − hardness) / (1 − hardness))`
     entre dureté et bord, `0` au-delà ;
   - incrément de touche : `flow × k_p × profil(q) × couverture_sélection / 255`.
3. **Accumulation et commit** :
   - les touches sont accumulées en **source-over** : `a_new = a + inc × (1 − a)` ;
   - alpha final du trait = `accum × opacity` ; chaque pixel touché est recalculé depuis la
     base avec la couleur de premier plan et le mode de fusion du pinceau (linéaire
     prémultiplié), puis stocké en RGBA8 sRGB ;
   - pour la gomme, `e = min(1, accum × opacity)` réduit l'alpha de la base
     (`a' = round(a × (1 − e))`, pixel transparent si alpha 0) sans utiliser la couleur ;
   - seules les tuiles intersectant l'union des boîtes de touches (bornées au document) sont
     recalculées et marquées sales ; aucune tuile hors zone n'est clonée ou invalidée.
4. **Transaction d'historique** : `begin_gesture` capture la base, `update_gesture` remplace
   l'entrée courante avec le contenu recalculé, `end_gesture` fige l'entrée unique du geste.
   L'annulation restaure la base exacte. Un geste sans pixel modifié ne crée pas d'entrée. Le
   résultat final ne dépend que de la séquence d'échantillons, pas du découpage en lots
   `update` (indépendance de cadence 120/60 Hz).
5. **FFI et UI** : commandes typées `begin`/`update`/`end` de trait, couleur de premier plan
   dans l'état de session et le snapshot ; Flutter dessine localement le curseur pinceau
   (cercle ou ellipse selon l'inclinaison), un doigt/stylet peint, deux doigts pan/zoom et
   annulent le geste outil en cours ; `API_VERSION` 0.4.1.

## Conséquences

- Positives :
  - cœur pur et déterministe, testable sans UI ; résultat indépendant de la cadence de mise à
    jour ;
  - mémoire proportionnelle aux seules tuiles touchées ; pas de copie pleine image ;
  - opacité du trait maîtrisée par construction (plafond après accumulation) ;
  - une seule entrée d'historique par geste, annulation exacte ;
  - supporte pression, inclinaison, stabilisation, flux, dureté, sélection et gomme sans
    duplication de moteur.
- Négatives / dette assumée :
  - la grille accumulée ajoute une mémoire de travail proportionnelle au trait (tuiles
    touchées) pendant le geste ;
  - le plafond d'opacité est appliqué après accumulation : un seul mélange du trait sur la base,
    ce qui diffère d'un mélange par touche pour certains modes non associatifs ;
  - la gomme M4 ne gère pas « Restaurer les pixels » (bascule conservée sans effet propre) ni
    les textures/dynamique de brosse avancées ;
  - les défauts `spacing = 0,08`, `tilt_sensitivity = 0,5` et ceux de la gomme (`smoothing =
    0,1`, `tilt_sensitivity = 0`) sont propres à notre moteur ;
  - le filtrage de paume est délégué à Android.
- Impacts :
  - `pixelity-core` : module `paint`, intégration aux tuiles et à la zone sale ;
  - `pixelity-app` : transaction de geste, calque actif, couleur de premier plan, snapshot ;
  - `pixelity-ffi` : commandes de trait, snapshot enrichi, `API_VERSION` 0.4.1 ;
  - Flutter : curseur local, gestes un doigt / deux doigts, panneau contextuel existant ;
  - tests : goldens internes pixel-exacts, test d'indépendance des lots, test de lecture
    sélection, bench 2048² et suivi input-to-photon sur appareil (`docs/PLAN.md` §6).

## Réversibilité

Coût **faible** : `BrushSettings`, `PointerSample` et `PaintStroke` sont des types de domaine
purs ; un autre modèle d'accumulation (par exemple par tuile avec pools de tampons ou
mélange par touche) peut remplacer l'implémentation interne sans changer les commandes FFI ni
l'UI, tant que le résultat de référence est mis à jour avec les goldens. Conditions de révision :
besoin de brosses texturées à mémoire élevée, de restauration sélective dans la gomme, de
mélange strictement par touche, ou d'un chemin GPU d'aperçu en M9.

## Références

- `docs/PLAN.md` §5 (M4), §6 (budget), §7.1 (seuils)
- `docs/FEATURES.md` PNT-01, PNT-02, PLT-03, UI-03
- `docs/analysis/specs/M4/PNT-01-pinceau.md` (formules et plages détaillées)
- `docs/analysis/specs/M4/PNT-02-gomme.md`
- `docs/analysis/specs/M4/UI-03-PLT-03-gestes-stylet.md`
- ADR-0007 (tuiles), ADR-0017 (historique), ADR-0019 (sélections et masques)
- `docs/clean-room/JOURNAL-M4.md`
