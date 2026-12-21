# ADJ-03 / ADJ-07 — Teinte, saturation, vibrance et étalonnage lift/gamma/gain

- Statut : implémenté et validé
- Domaine : couleur
- Cible : MVP (ADJ-03) / V1 (ADJ-07)
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:hue-saturation — https://support.apple.com/guide/pixelmator-pro/hue-saturation/mac | 2026-12-14 | Guide v5.0 : réglage de teinte, saturation et luminance par bandes de couleur, vibrance avec protection des tons de peau (reformulé). |
| SRC-02 | G:color-grade — https://support.apple.com/guide/pixelmator-pro/color-grade/mac | 2026-12-14 | Guide v5.0 : étalonnage par roues lift/gamma/gain appliquées aux ombres, tons moyens et hautes lumières, avec préservation de la luminosité (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteurs `hsl` (8 bandes, teinte −180..180°, saturation/luminance −1..1, chevauchement 0..1 défaut 0,5), `vibrance` (vibrance/saturation −1..1, protection des tons de peau défaut 1), `colorBalance` (plage Ombres/Tons moyens/Hautes lumières, teinte 0..360° défaut 180°, intensité 0..1 défaut 0, préservation de la luminosité défaut 1). |
| SRC-04 | `docs/FEATURES.md` §4 (ADJ-03, ADJ-07) | 2026-12-14 | ADJ-03 « par bandes » (MVP) ; ADJ-07 lift/gamma/gain (V1). |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Ajuster sélectivement les teintes présentes dans l'image (huit familles de couleurs avec
transition douce), renforcer ou calmer les couleurs peu saturées sans caricaturer les peaux,
et donner une intention colorée aux ombres, tons moyens et hautes lumières tout en gardant la
luminosité perçue.

## Comportement attendu

- Entrées : `LinRgba` linéaire sRGB D65 prémultiplié du document, paramètres des opérateurs,
  éventuelle opacité/masque de calque de réglage.
- Sorties : tampon linéaire prémultiplié modifié, alpha inchangé ; paramètres non destructifs
  conservés dans l'instance/calque et l'historique.
- Non destructif : oui — les tuiles ne sont jamais réécrites ; annulation/rétablissement
  restaurent exactement paramètres et rendu.
- Interaction avec : pile de calques de réglage (ordre non commutatif), modes de fusion,
  masques, comparaison avant/après, preview/final.

## Paramètres

### `hsl` — Teinte, saturation, luminance par bandes

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `band` | choix | Rouge, Orange, Jaune, Vert, Cyan, Bleu, Violet, Magenta | Rouge | — | — | Sélectionne la bande éditée ; le cœur stocke un triplet par bande, tous neutres à l'initialisation. |
| `hue` | curseur | −180..180 | 0 | 1 | ° | Décalage angulaire appliqué à la bande sélectionnée. |
| `saturation` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Facteur multiplicatif de chroma : `1 + saturation` (0 à −1, doublé à +1). |
| `luminance` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Facteur sur la clarté OKLab : `2^luminance`. |
| `overlap` | curseur | 0..1 | 0,5 | 0,01 | % (affichage) | Élargit le recouvrement des fenêtres angulaires autour des centres de bandes. |

### `vibrance` — Vibrance et saturation

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `vibrance` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Action renforcée sur les couleurs peu saturées. |
| `saturation` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Action globale sur le chroma. |
| `skinProtect` | bascule | 0 / 1 | 1 | — | — | Atténue vibrance et saturation sur les teintes estimées comme tons de peau. |

### `colorBalance` — Étalonnage lift/gamma/gain

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `range` | choix | Ombres, Tons moyens, Hautes lumières | Ombres | — | — | Sélectionne la plage éditée ; le cœur stocke un couple (teinte, intensité) par plage, neutre par défaut. |
| `hue` | curseur | 0..360 | 180 | 1 | ° | Direction colorée dans le plan chromatique OKLab (0° = +a, 90° = +b, 180° = −a, 270° = −b). |
| `amount` | curseur | 0..1 | 0 | 0,01 | % (affichage) | Intensité de la contribution de la plage. |
| `preserveLuminosity` | bascule | 0 / 1 | 1 | — | — | Ramène la luminance Rec. 709 linéaire à sa valeur avant étalonnage. |

## Algorithme de référence

Défini par nous, dans l'espace de travail linéaire sRGB D65 ; les conversions perceptuelles
utilisent OKLab (matrices normalisées publiques de linéaire sRGB vers LMS puis OKLab). Pour
les trois opérateurs, le pixel est dé-prémultiplié (`c = rgb / a`), traité, borné à
`[0, 1]` par canal, puis re-prémultiplié ; `a = 0` est ignoré et l'alpha n'est jamais modifié.

1. **Bandes HSL** : conversion du pixel linéaire en OKLCh `(L, C, h)` avec `h` en degrés
   `[0, 360)`. Centres des huit bandes : Rouge 0°, Orange 30°, Jaune 60°, Vert 120°,
   Cyan 180°, Bleu 240°, Violet 285°, Magenta 330°. Pour chaque bande `i`, la distance
   angulaire circulaire est `d_i = min(|h − c_i|, 360 − |h − c_i|)` et la demi-largeur
   `W = 15° + 60°·overlap`. Le poids brut est `max(0, 1 − d_i / W)` ; si tous les poids sont
   nuls, la bande de centre le plus proche reçoit le poids 1 ; les poids sont enfin normalisés
   pour sommer à 1. À `overlap = 0`, chaque bande n'agit qu'autour de son centre avec une
   transition nette ; à `overlap = 1`, les transitions sont larges et additives sans
   discontinuité.
2. **Application HSL** : on calcule les cumuls pondérés
   `Δh = Σ w_i·hue_i`, `s = Σ w_i·saturation_i`, `l = Σ w_i·luminance_i`. Puis :
   `h' = h + Δh` (modulo 360), `C' = C·max(0, 1 + s)`, `L' = clamp(L·2^l, 0, 1)`. La
   conversion inverse OKLab → linéaire sRGB est suivie d'un écrêtage `[0, 1]`. Un pixel
   achromatique (`C ≈ 0`) garde une teinte arbitraire sans effet visible ; le calcul reste
   fini et déterministe. Tous les paramètres à zéro donnent l'identité exacte.
3. **Vibrance et saturation** : toujours en OKLCh. Soit `w_v = 1 − clamp(C / 0,25, 0, 1)`
   (poids fort pour les couleurs peu saturées, nul au-delà de `C = 0,25`). Le facteur global
   de saturation est `k_s = 1 + saturation` ; le facteur vibrance est
   `k_v = 1 + vibrance·w_v`. La protection des tons de peau, si `skinProtect = 1`, calcule
   `w_skin` comme le produit : fenêtre de teinte centrée sur 55° de demi-largeur 25°
   (transition douce), fenêtre de clarté `L ∈ [0,25 ; 0,95]`, et atténuation progressive
   au-delà de `C = 0,20`. Sur les peaux, les deux effets sont réduits d'un facteur 0,25 :
   `k_eff = 1 + (k_s·k_v − 1)·(1 − 0,75·w_skin)`. Le chroma devient
   `C' = max(0, C·k_eff)`, `L` et `h` inchangés ; conversion inverse et écrêtage `[0, 1]`.
   La détection de peau est une heuristique définie par nous, sans ML.
4. **Étalonnage lift/gamma/gain** : pour chaque plage on stocke `(hue_r, amount_r)` (défaut
   `(180, 0)`), soit une direction chromatique unitaire `dir_r` obtenue en convertissant en
   linéaire sRGB un OKLab `(L = 0,65, a = 0,15·cos h, b = 0,15·sin h)`, en soustrayant la
   moyenne des canaux (direction de luminance nulle) puis en normalisant par la valeur absolue
   maximale des canaux (si nulle, direction nulle). Les poids de plage sont calculés sur la
   luminance linéaire `Y` du pixel : `w_s = 1 − smoothstep(0,05 ; 0,50 ; Y)`,
   `w_h = smoothstep(0,50 ; 0,95 ; Y)`, `w_m = clamp(1 − w_s − w_h, 0, 1)`, où
   `smoothstep(a,b,x)` est la rampe cubique usuelle. Les contributions sont
   `v_r = amount_r·w_r·dir_r` (triplet RGB). On applique dans l'ordre :
   - **lift** (ombres) : `c' = c + v_s` ;
   - **gamma** (tons moyens) : pour chaque canal `c' = c^(1 / max(0,1 + v_m,c))` (exposant
     borné à `[0,1 ; 10]`, `c = 0` restant 0) ;
   - **gain** (hautes lumières) : `c' = c·(1 + v_h,c)`, facteur borné `[0, 4]`.
   Si `preserveLuminosity = 1`, on calcule `Y_avant` et `Y_après` (Rec. 709 linéaire) et on
   multiplie les canaux par `Y_avant / max(Y_après, 1e-6)` ; si `Y_après < 1e-6`, on conserve
   le résultat neutre. Les canaux sont enfin bornés `[0, 1]`. À `amount = 0` pour les trois
   plages, l'opérateur est neutre.
5. **Ordre et neutralité** : chaque opérateur est une instance distincte dans la pile ;
   l'ordre entre `hsl`, `vibrance` et `colorBalance` est celui des calques. Dans chaque
   opérateur, les paramètres par défaut produisent l'identité exacte (`is_neutral`). Un
   glissement de curseur est coalescé en une entrée d'historique.

## Cas limites

- Tous paramètres neutres : golden pixel-exact avec la source.
- `saturation = −1` en HSL ou vibrance : chroma ramené à 0 (gris de même `L` OKLab) ; avec
  l'atténuation peau, le facteur effectif reste ≥ 0,25 sur une peau protégée.
- `hue = ±180°` en HSL : demi-tour de teinte modulo 360° ; pas de division par zéro.
- `overlap = 0` ou `1` : somme des poids toujours normalisée à 1 ; un pixel pile entre deux
  bandes est réparti de façon déterministe par la règle du plus proche.
- Pixel achromatique (noir, blanc, gris) : la teinte est indéfinie mais chroma nul → aucune
  couleur inventée ; `L'` reste borné.
- `contrast` n'est pas concerné ici ; pour l'étalonnage, `Y = 0` (pixel noir) avec lift non
  nul crée une contribution colorée additive, cohérente avec lift, puis bornée.
- Pixels très saturés : la conversion inverse OKLab peut produire des canaux hors `[0,1]`,
  écrêtés par canal.
- `amount = 1`, `hue` quelconque : vecteurs bornés, exposants gamma bornés, pas de `NaN`.
- Alpha 0 : pixel ignoré ; alpha partiel : alpha inchangé.
- Image 1×1, 12 MP : traitement par pixel sans état global, parallélisable par tuile.
- Valeurs non finies : ramenées aux défauts du catalogue ; paramètres hors plage bornés.

## Critères d'acceptation

- [ ] Identité exacte pour les trois opérateurs lorsque tous les paramètres sont à leurs
      défauts (goldens pixel-exacts).
- [ ] HSL : une mire de teintes pures modifiée dans une bande n'affecte significativement que
      les teintes de cette bande à `overlap = 0` ; la somme des poids vaut 1 pour tout `h` et
      tout `overlap` (test unitaire).
- [ ] Vibrance : à `vibrance > 0`, l'augmentation relative de chroma est strictement plus
      forte sur un échantillon peu saturé que sur un échantillon très saturé ; avec
      `skinProtect = 1`, l'effet sur les teintes de peau de référence est atténué par rapport
      à `skinProtect = 0`.
- [ ] Étalonnage : `preserveLuminosity = 1` conserve la luminance Rec. 709 avant écrêtage à
      `10⁻⁴` près ; l'ordre lift → gamma → gain est respecté ; chaque plage agit
      préférentiellement sur sa zone tonale.
- [ ] Comparaison au corpus synthétique : ΔE00 moyen ≤ 1,0, max ≤ 3,0 sur les scénarios
      unitaires documentés ; goldens internes déterministes pour les scénarios combinés.
- [ ] Alpha inchangé, pixels transparents inchangés, undo/redo exacts, preview/final
      identiques ; aucun calcul de pixels en Flutter.
- [ ] Performance : 12 MP ≤ 300 ms par opérateur sur appareil cible ; sliders en preview
      ≥ 30 fps sur le viewport visible.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Les conversions et espaces (OKLab/OKLCh), les centres et largeurs des bandes, la
  normalisation des poids, le modèle de vibrance et l'heuristique de protection des peaux
  sont **définis par nous** : la référence documente les familles de couleurs et les contrôles,
  pas ces formules.
- Le catalogue expose une seule paire teinte/intensité par plage d'étalonnage (roues
  simplifiées en coordonnées polaires) ; le cœur stocke un triplet par plage et applique les
  contributions lift/gamma/gain définies ci-dessus, avec préservation de luminosité optionnelle.
- Le sélecteur `band` et le sélecteur `range` sont des contrôles d'édition : ils n'ont pas
  d'effet propre sur les pixels au-delà du triplet/couple stocké pour la bande ou la plage
  active.
- La protection des tons de peau est heuristique et chromatique ; aucun modèle de
  segmentation ni détection de visage n'est utilisé en M5.
- Les tests de validation portent sur un corpus synthétique en M5 ; le corpus photo complet
  reste prévu pour la validation finale.

## Adaptations Android

- Le sélecteur de bande (8 pastilles/libellés) et le sélecteur de plage (3 segments) sont des
  contrôles tactiles à cibles ≥ 48 dp ; chaque bande/plage conserve ses valeurs en mémoire
  lors du changement de sélection.
- La teinte d'étalonnage est présentée par un curseur angulaire ou un nuancier simplifié
  (généré depuis le descripteur, sans pixels calculés en Dart) ; intensité et curseurs HSL
  restent dans le panneau contextuel.
- Mode tablette : panneau unique à droite conformément à ADR-0014 ; thème sombre par défaut,
  retour haptique optionnel à la validation, aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Validé (tests unitaires, corpus analytique, goldens) | `core/pixelity-core/tests/adjustments.rs` (`teinte_saturation_luminance`, `vibrance_et_protection_des_peaux`, `etalonnage_et_melangeur_de_canaux`, `alpha_transparence_et_pixels_transparents`) ; corpus `core/pixelity-render-cpu/tests/m5_color_corpus.rs` : effets directionnels HSL/vibrance/étalonnage et références analytiques `hsl` SSIM 1,000000 ΔE00 0,0001/0,4573, `vibrance` 0,999998 0,0142/0,7803, `colorBalance` 1,000000 0,0006/0,5159 ; goldens `m5_hsl_vibrance`, `m5_color_balance_mixer` ; UI (18 réglages, courbes, avant/après). Limite : implémentation HSL/vibrance en sRGB encodé et étalonnage linéaire simplifié par rapport aux formules OKLab de la fiche (voir `docs/M5.md` §6). |
