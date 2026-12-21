# ADJ-02 — Exposition, luminosité et contraste

- Statut : implémenté et validé
- Domaine : couleur
- Cible : MVP
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:exposure — https://support.apple.com/guide/pixelmator-pro/exposure/mac | 2026-12-14 | Guide v5.0 : réglage d'exposition en valeurs d'arrêt, luminosité, contraste, point noir et récupération des hautes lumières, avec option de préservation de la luminance (reformulé). |
| SRC-02 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteur `exposure` : Exposition −4..4 EV (défaut 0, pas 0,01), Luminosité −1..1 (défaut 0), Contraste −1..1 (défaut 0), Point noir −0,5..0,5 (défaut 0), Récupération 0..1 (défaut 0), bascule Préserver la luminance (défaut 1). |
| SRC-03 | `docs/FEATURES.md` §4 (ADJ-02) | 2026-12-14 | Priorité MVP, source G:exposure. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Corriger l'exposition et le contraste d'une image tout en gardant le contrôle des noirs, des
hautes lumières et de la fidélité des teintes, sans écraser les pixels source.

## Comportement attendu

- Entrées : `LinRgba` linéaire sRGB D65 prémultiplié issu du profil du document, paramètres du
  réglage, éventuelle opacité/masque de calque de réglage.
- Sorties : tampon linéaire prémultiplié modifié, alpha inchangé ; réglage non destructif
  stocké dans l'instance/calque et inclus dans l'historique.
- Non destructif : oui — aucun pixel de tuile écrasé ; l'undo restaure exactement l'état
  antérieur.
- Interaction avec : autres réglages dans l'ordre de la pile, calques de réglage, masques,
  modes de fusion, comparaison avant/après, preview/final partagés.

## Paramètres

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `exposure` | curseur | −4..4 | 0 | 0,01 | EV | Gain linéaire `2^exposure`. |
| `brightness` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Courbe de tons moyens, extrémités 0 et 1 conservées. |
| `contrast` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Contraste autour du pivot 0,18 en linéaire. |
| `blackPoint` | curseur | −0,5..0,5 | 0 | 0,01 | — | Point noir signé ; positif écrase les ombres, négatif les relève. |
| `recovery` | curseur | 0..1 | 0 | 0,01 | % (affichage) | Compression douce des hautes lumières au-dessus d'un genou. |
| `preserveLuminance` | bascule | 0 / 1 | 1 | — | — | `1` : chaîne tonale appliquée à la luminance puis report sur les canaux ; `0` : par canal. |

## Algorithme de référence

Défini par nous dans le moteur, dans l'espace de travail linéaire sRGB D65. Toutes les
opérations se font sur la couleur **dé-prémultipliée** (`c_i = rgb_i / a`), l'alpha `a` n'étant
jamais modifié.

1. **Chaîne tonale scalaire `f(x)`** appliquée à une valeur linéaire non négative `x` (étendue
   au-delà de 1 pour ne pas écrêter avant la récupération) :
   - **Exposition** : `x₁ = x · 2^exposure` ;
   - **Point noir** : `x₂ = (x₁ − b) / (1 − b)` avec `b = blackPoint`. Pour `b > 0`, les
     valeurs sous `b` deviennent négatives puis sont écrêtées à 0 (écrasement des ombres) ;
     pour `b < 0`, les ombres sont relevées et le blanc reste fixé à 1 ;
   - **Luminosité** : `x₃ = x₂^(2^(−brightness))` si `x₂ > 0`, `x₂` conservé si `x₂ ≤ 0` ; à
     `brightness = 0` la courbe est l'identité ;
   - **Contraste** : `x₄ = p + (x₃ − p) · 2^contrast`, avec pivot `p = 0,18` en linéaire ;
   - **Récupération** : soit `k = 1 − 0,5·recovery` (genou). Si `x₄ ≤ k` ou `recovery = 0`,
     `x₅ = x₄`. Sinon `x₅ = k + (1 − k) · tanh((x₄ − k) / (1 − k))`, qui reste continu avec
     une pente 1 au genou et comprime les valeurs proches et au-delà de 1 sans les écrêter
     brutalement ;
   - **Borne finale** : `f(x) = clamp(x₅, 0, 1)`.
2. **Mode `preserveLuminance = 1`** : on calcule la luminance linéaire Rec. 709
   `Y = 0,2126·r + 0,7152·v + 0,0722·b` du pixel dé-prémultiplié, puis `Y' = f(Y)`. Si
   `Y > 1e-6`, les canaux sont multipliés par `Y' / Y` (la chromaticité et donc la teinte sont
   préservées autant que possible) ; sinon le pixel est neutre `(Y', Y', Y')`. Les canaux
   résultants sont ensuite bornés à `[0, 1]`.
3. **Mode `preserveLuminance = 0`** : `f` est appliquée indépendamment à `r`, `v`, `b`. Les
   canaux peuvent se désaturer ou se décaler lors de l'écrêtage, ce qui est le comportement
   attendu de ce mode.
4. **Prémultiplication et alpha** : les canaux bornés sont re-multipliés par `a` ; `a` reste
   inchangé. Un pixel `a = 0` est ignoré et reste `(0, 0, 0, 0)`. Si `a` est très petit, les
   calculs se font en `f32` dé-prémultiplié sans division par zéro.
5. **Ordre des opérations** : à l'intérieur du réglage, l'ordre est exactement exposition →
   point noir → luminosité → contraste → récupération → borne. Le réglage s'applique comme un
   tout à son emplacement dans la pile de calques ; les paramètres neutres produisent
   l'identité exacte.
6. **Neutre et historique** : `exposure = 0`, `brightness = 0`, `contrast = 0`,
   `blackPoint = 0`, `recovery = 0` donnent `f(x) = x` ; `is_neutral` est vrai et aucun pixel
   n'est parcouru. Un glissement de curseur coalesce ses mises à jour en une entrée
   d'historique réversible.
7. **Interface** : les courbes ci-dessus sont évaluées côté Rust uniquement ; Flutter dessine
   les curseurs et transmet les valeurs. Aucune approximation de courbe n'est faite en Dart.

## Cas limites

- Tous paramètres à zéro : golden pixel-exact avec l'image source, même avec
  `preserveLuminance = 0`.
- `exposure = ±4 EV` : gain `1/16` ou `16`, valeurs écrêtées en fin de chaîne ; aucun `NaN`.
- `blackPoint = 0,5` : dénominateur `0,5`, les valeurs sous 0,5 tombent à 0 puis écrêtées ;
  `blackPoint = −0,5` : dénominateur `1,5`, les ombres sont relevées sans diviser par zéro.
- `brightness = ±1` : exposants `2^∓1` (0,5 ou 2) appliqués aux valeurs strictement
  positives ; à `x = 0`, la valeur reste 0.
- `contrast = −1` ou `1` : facteur 0,5 ou 2 autour de 0,18 ; les valeurs négatives sont
  écrêtées à 0 en fin de chaîne.
- `recovery = 0` : pas de compression ; `recovery = 1` : genou à 0,5, compression maximale
  mais monotone et bornée à 1.
- Pixel noir `Y = 0` avec `preserveLuminance = 1` et point noir négatif : le pixel devient un
  gris neutre `f(0)` au lieu d'une division par zéro.
- Pixel coloré très saturé : le report `Y'/Y` peut dépasser 1 sur un canal ; l'écrêtage final
  est appliqué par canal comme documenté.
- Pixel totalement transparent : inchangé ; alpha partiel : alpha strictement conservé.
- Image 1×1, image très grande 12 MP : traitement par pixel sans allocation globale ;
  parallélisable par tuile sans changement de résultat.
- Valeurs non finies reçues du pont : bornées à la plage du catalogue, non finies ramenées au
  défaut.

## Critères d'acceptation

- [ ] Neutre : tous les paramètres par défaut donnent un résultat **pixel-exact** identique à
      la source (golden).
- [ ] Formules : tests unitaires des bornes (`exposure ±4`, `brightness ±1`, `contrast ±1`,
      `blackPoint ±0,5`, `recovery 0/1`) sans NaN ni panique, monotones et bornées.
- [ ] `preserveLuminance = 1` conserve la luminance cible à l'arrondi près avant écrêtage de
      canal ; `preserveLuminance = 0` applique la même courbe aux trois canaux.
- [ ] Comparaison au corpus synthétique : ΔE00 moyen ≤ 1,0, max ≤ 3,0 sur les scénarios
      d'exposition seuls ; les scénarios combinés sont documentés dans les goldens internes
      déterministes.
- [ ] Alpha strictement inchangé ; pixels transparents inchangés ; undo/redo restaurent
      exactement paramètres et rendu.
- [ ] Preview et rendu final identiques ; aucun calcul de pixels côté Flutter.
- [ ] Performance : passe complète 12 MP ≤ 300 ms sur appareil cible ; curseur en preview
      ≥ 30 fps sur le viewport visible (cache/dirty-rect).
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Les courbes précises (point noir `(x − b)/(1 − b)`, luminosité en puissance
  `x^(2^(−b))`, contraste pivot 0,18 linéaire, genou de récupération
  `k = 1 − 0,5·recovery` avec `tanh`) sont **définies par nous** : la documentation publique
  décrit les contrôles et leur intention, pas leurs formules internes.
- Le mode `preserveLuminance` applique toute la chaîne tonale à la luminance Rec. 709 linéaire
  et reporte le rapport sur les canaux ; il ne prétend pas reproduire un algorithme de
  préservation de teinte propriétaire.
- La récupération des hautes lumières est une compression douce des valeurs linéaires restant
  dans le tampon ; elle ne reconstruit pas des informations absentes des pixels source.
- Le point noir est défini en linéaire, ce qui donne un écrasement plus progressif que dans
  un espace encodé ; choix cohérent avec l'invariant d'espace de travail CLR-04.
- Les tests de comparaison M5 portent sur un corpus synthétique ; la validation photo complète
  suit le calendrier de `PLAN.md` §7.

## Adaptations Android

- Curseurs générés depuis le catalogue, cibles ≥ 48 dp ; `exposure` affiche l'unité `EV`,
  les autres en pourcentage d'interface ; double-toucher un curseur ou un bouton de
  réinitialisation remet le réglage à ses défauts.
- Un glissement continu met à jour l'aperçu à au moins 30 fps via anti-rebond viewport ; la
  validation (relâchement) crée une entrée d'historique coalescée.
- La bascule « Préserver la luminance » est un interrupteur à libellé explicite ; thème sombre
  par défaut, retour haptique optionnel, aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Validé (tests unitaires, corpus analytique, golden, benchmark) | `core/pixelity-core/tests/adjustments.rs` (`exposition_double_le_lineaire_et_neutre_si_zero`, `exposition_contraste_point_noir_et_recuperation`, `defauts_neutres_et_non_neutres`) ; corpus `core/pixelity-render-cpu/tests/m5_color_corpus.rs` : référence analytique `exposure` SSIM 1,000000, ΔE00 moyen 0,0010, max 0,6873 ; golden `m5_exposure_wb` ; benchmark `adjustment_bench` (calque `exposure` + `curves` : 26,91 ms médiane preview, 208,99 ms 12 MP, `docs/benchmarks/M5-couleur.md`). Formules livrées : gain `2^EV`, point noir additif, luminosité additive `0,25·B`, contraste en sRGB encodé autour de 0,5, récupération `x/(1 + recovery·x⁴/4)` ; `preserveLuminance` conserve le rapport via la luminance Rec. 709 (variantes simplifiées, voir `docs/M5.md` §6). |
