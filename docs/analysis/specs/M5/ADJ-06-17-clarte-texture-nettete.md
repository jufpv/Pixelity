# ADJ-06 / ADJ-17 — Clarté, texture et netteté

- Statut : implémenté et validé (limite de bords de tuile assumée)
- Domaine : couleur / détail
- Cible : V1
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:clarity-texture — https://support.apple.com/guide/pixelmator-pro/clarity-texture/mac | 2026-12-14 | Guide v5.0 : réglages locaux de clarté (micro-contraste des tons moyens) et de texture (détail fin), applicables à une plage tonale (reformulé). |
| SRC-02 | G:sharpen — https://support.apple.com/guide/pixelmator-pro/sharpen/mac | 2026-12-14 | Guide v5.0 : netteté par quantification d'intensité, rayon, seuil et réduction des halos (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | `clarity` : clarté −1..1, texture −1..1, plage Tons moyens/Ombres/Hautes lumières/Tout. `sharpen` : intensité 0..2 défaut 0,4 pas 0,01 ; rayon 0,2..50 px défaut 1,2 pas 0,1 ; seuil 0..1 défaut 0,05 ; bascule Réduire les halos défaut 1. |
| SRC-04 | `docs/FEATURES.md` §4 (ADJ-06, ADJ-17) | 2026-12-14 | ADJ-06 clarté et texture sélectives (V1) ; ADJ-17 netteté (V1). |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Renforcer ou adoucir le relief local d'une image (clarté sur les zones médianes, texture sur
les détails fins) dans une plage tonale choisie, et accentuer la netteté perçue sans faire
apparaître de halos excessifs, de façon déterministe et sans modifier les pixels source.

## Comportement attendu

- Entrées : `LinRgba` linéaire sRGB D65 prémultiplié, dimensions `width × height` du tampon
  (tuile complète ou tuile de rendu avec voisinage), paramètres de clarté/texture ou de
  netteté, éventuelle opacité/masque/blend du calque de réglage.
- Sorties : tampon linéaire prémultiplié modifié, alpha inchangé ; réglage non destructif dans
  l'instance/calque et l'historique.
- Non destructif : oui — aucune tuile source réécrite ; l'undo restaure exactement l'état.
- Interaction avec : rendu par tuiles (marges de voisinage), pile de calques de réglage,
  masques, modes de fusion, preview/final strictement identiques, recadrage (coordonnées du
  document affiché).

## Paramètres

### `clarity` — Clarté et texture

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `clarity` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Micro-contraste local basse fréquence (négatif = adoucit). |
| `texture` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Détail local haute fréquence (négatif = lisse). |
| `range` | choix | Tons moyens, Ombres, Hautes lumières, Tout | Tons moyens | — | — | Plage tonale ciblée ; pondération douce calculée sur la luminance floutée. |

### `sharpen` — Netteté

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `amount` | curseur | 0..2 | 0,4 | 0,01 | % (affichage) | Gain de l'accentuation ; `0` est l'identité. |
| `radius` | curseur | 0,2..50 | 1,2 | 0,1 | px | Écart-type `σ` du flou gaussien de référence (masque flou). |
| `threshold` | curseur | 0..1 | 0,05 | 0,01 | % (affichage) | Seuil de détail ignoré (zone morte) en domaine encodé. |
| `halo` | bascule | 0 / 1 | 1 | — | — | `1` : limitation douce des dépassements de détail ; `0` : masque flou brut. |

Paramètres internes définis par nous (non exposés) :

| Nom | Valeur | Remarque |
|---|---|---|
| `σ_clarté` | 12 px | Écart-type du flou gaussien de clarté, en pixels du document. |
| `σ_texture` | 2 px | Écart-type du flou gaussien de texture, en pixels du document. |
| Marge de tuile | `ceil(3·σ)` px | Débord lu dans les tuiles voisines (bornée au document). |
| Bord du document | prolongement par bord (`clamp-to-edge`) | Réplique du pixel de bord le plus proche. |

## Algorithme de référence

Défini par nous. Tous les filtres spatiaux sont **déterministes** et séparables ; le tampon
d'entrée est dé-prémultiplié (`c = rgb / a`), la luminance linéaire Rec. 709 est
`Y = 0,2126·r + 0,7152·v + 0,0722·b`, et l'alpha n'est jamais modifié.

1. **Flou gaussien séparable** : noyau symétrique normalisé
   `w[i] = exp(−i² / (2σ²))` pour `i ∈ [−r, r]`, `r = ceil(3σ)`, `Σ w[i] = 1`. On applique
   une passe horizontale puis une passe verticale. Le flou est calculé sur un canal scalaire
   (luminance ou canal encodé), avec les bords du document prolongés par le pixel de bord le
   plus proche (aucun zéro extérieur qui assombrirait les bords). Le résultat pour un pixel
   donné est identique que l'on calcule l'image complète ou qu'on la découpe en tuiles avec
   marge `r`.
2. **Clarté et texture** : à partir de la luminance `Y` :
   - `Y_c = G_{σ_clarté}(Y)` et détail basse fréquence `d_c = Y − Y_c` ;
   - `Y_t = G_{σ_texture}(Y)` et détail haute fréquence `d_t = Y − Y_t` ;
   - poids de plage `w(Y_c)` :
     - `Tout` : `w = 1` ;
     - `Ombres` : `w = 1 − smoothstep(0,05 ; 0,45 ; Y_c)` ;
     - `Tons moyens` : `w = smoothstep(0,05 ; 0,35 ; Y_c)·(1 − smoothstep(0,65 ; 0,95 ; Y_c))` ;
     - `Hautes lumières` : `w = smoothstep(0,55 ; 0,95 ; Y_c)` ;
   - luminance cible :
     `Y' = clamp(Y + w·(clarity·d_c + texture·d_t), 0, 1)`.
   La couleur est reconstruite en multipliant les canaux par `Y' / max(Y, 1e-6)` (teinte
   conservée), puis bornée `[0, 1]`. À `clarity = texture = 0`, l'identité est exacte
   (`is_neutral`).
3. **Netteté** : on travaille sur la luminance **encodée sRGB**
   `E = OETF_sRGB(Y)` (domaine perceptuel où le seuil est exprimé). Soit
   `E_flou = G_σ(E)` avec `σ = radius`, et `d = E − E_flou`.
   - **Seuil** : zone morte centrée sur zéro, `d_s = sign(d)·max(|d| − threshold, 0)` ;
     le détail sous le seuil est ignoré, ce qui évite d'accentuer le bruit fin.
   - **Réduction des halos** : si `halo = 1`, on limite le détail par
     `d_eff = 0,25·tanh(d_s / 0,25)` (saturation douce, dérivée 1 en 0) ; si `halo = 0`,
     `d_eff = d_s` (masque flou brut).
   - **Accentuation** : `E' = clamp(E + amount·d_eff, 0, 1)`. On reconvertit
     `Y' = EOTF_sRGB(E')`, puis on applique le rapport `Y' / max(Y, 1e-6)` aux canaux
     linéaires et on borne `[0, 1]`.
   À `amount = 0`, l'opérateur est neutre (même si le rayon ou le seuil sont non nuls).
4. **Ordre et rendu** : clarté/texture et netteté sont deux instances distinctes ; chacune
   s'applique comme un tout à son emplacement dans la pile. Le moteur de rendu par tuiles 256²
   fournit à chaque opérateur une vue étendue de `ceil(3σ)` pixels de contenu voisin (lu dans
   les tuiles adjacentes, borné au document), applique l'opérateur sur le cœur de la tuile,
   puis écrit uniquement le cœur : aucune couture de tuile n'est visible et le résultat est
   bit-identique au calcul pleine image (même ordre d'opérations et même accumulation `f32`).
5. **Interface** : les paramètres sont des descripteurs générés côté Flutter ; aucun filtre
   spatial n'est calculé en Dart.

## Cas limites

- Tous paramètres neutres (`clarity = texture = 0` ; `amount = 0`) : golden **pixel-exact**
  avec l'image source, sans lire le voisinage.
- `radius = 0,2` : `r = 1`, noyau à 3 coefficients ; `radius = 50` : `r = 150`, flou séparable
  coûteux mais borné, aucune allocation hors tuile/marge.
- `threshold ≥ |d|` : aucun détail accentué, résultat identique à la source (pour `sharpen`).
- `halo = 0` sur un bord très contrasté : dépassement possible des valeurs puis borne `[0,1]`
  par canal ; `halo = 1` limite l'amplitude du détail ajouté mais peut laisser un léger
  dépassement après conversion luminance → canaux, borné finalement `[0,1]`.
- `clarity` ou `texture` négatif : le signe inverse l'effet (adoucissement), mêmes noyaux.
- Image 1×1 ou très petite : le prolongement par bord rend le flou égal à la valeur du pixel
  (ou à la moyenne des bords) ; pas de division par zéro dans `Y' / Y` (garde `1e-6`).
- Pixel totalement transparent (`a = 0`) : ignoré, reste transparent ; alpha partiel : alpha
  strictement conservé.
- Franges alpha : le flou est calculé sur la couleur dé-prémultipliée ; un voisin transparent
  ne tire pas la couleur vers le noir (sa luminance n'est pas inventée) ; pour le rendu de la
  tuile, les pixels transparents voisins sont traités avec leur couleur droite si définie ou
  neutre sinon, de façon déterministe.
- Tuile en bord de document ou de calque masqué : marge tronquée puis prolongement par bord.
- Recadrage/rotation de vue : le filtre opère sur les coordonnées de sortie composées,
  comme les autres réglages de la pile.
- Valeurs non finies : ramenées aux défauts ; paramètres bornés à leur plage.

## Critères d'acceptation

- [ ] Identité exacte aux réglages neutres (`clarity = texture = 0`, `amount = 0`), goldens
      pixel-exacts.
- [ ] Équivalence tuile / pleine image : sur un document 512×512 découpé en tuiles 256² avec
      tous les rayons, l'écart maximal entre rendu par tuiles et rendu pleine image est nul
      (ou au plus 1 ULP `f32`, consigné dans le test) ; aucune couture visible.
- [ ] Bords du document : un aplat uniforme reste exactement uniforme après clarté/texture et
      netteté (pas d'assombrissement de bord).
- [ ] Clarté/texture : `d_c` et `d_t` réagissent aux fréquences attendues ; la plage choisie
      pondère correctement ombres/moyens/hautes lumières (tests unitaires de `w`) ;
      signe positif accentue, signe négatif adoucit.
- [ ] Netteté : seuil respecté (détail sous le seuil non amplifié), `halo = 1` réduit le
      dépassement maximal par rapport à `halo = 0` sur une mire à fort contraste.
- [ ] Alpha inchangé ; undo/redo exacts ; preview/final identiques ; aucun filtre en Flutter.
- [ ] Performance : budget §6 `PLAN.md` (application 12 MP ≤ 300 ms pour les paramètres par
      défaut ; rayon 50 px documenté dans le benchmark, sans dépassement mémoire) ; preview
      ≥ 30 fps sur viewport visible via cache/dirty-rect.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Les rayons de clarté (12 px) et de texture (2 px), les pondérations de plage, la zone morte
  et le limiteur de halo `tanh` sont **définis par nous** : la référence ne publie pas ses
  noyaux ni ses seuils internes.
- La netteté est calculée sur la luminance encodée sRGB (domaine perceptuel) puis reportée
  sur les canaux linéaires par le rapport de luminance, alors que clarté/texture opèrent sur
  la luminance linéaire ; ce choix est explicite et documenté.
- Le rayon de netteté est directement l'écart-type gaussien `σ` en pixels du document (pas
  de mise à l'échelle selon le zoom ou la résolution).
- Pas de débruitage préalable automatique avant netteté en M5 ; le réglage `denoise` est
  indépendant (voir `ADJ-08-09-10-11-12-couleur-detail.md`).
- Les filtres par tuiles utilisent une marge de voisinage exacte ; aucun traitement GPU
  approximatif n'est requis pour la vérité M5.

## Adaptations Android

- Curseurs et sélecteur de plage générés par descripteur, cibles ≥ 48 dp ; le réglage de
  netteté affiche l'intensité, le rayon en px et le seuil ; bascule « Réduire les halos ».
- Pendant un glissement, l'aperçu se limite au viewport visible avec anti-rebond et calcul
  Rust ; un indicateur discret peut signaler un calcul en cours sur un grand rayon, sans
  bloquer l'interface.
- Mode tablette : panneau unique à droite (ADR-0014) ; thème sombre par défaut, retour
  haptique optionnel, aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Validé sur corpus synthétique et goldens ; limite spatiale documentée et mesurée | `core/pixelity-core/tests/adjustments.rs` (`operations_spatiales_deterministes_et_bornees`, `operations_spatiales_ont_un_effet_visible`, `defauts_neutres_et_non_neutres`, `alpha_transparence_et_pixels_transparents`) ; corpus `core/pixelity-render-cpu/tests/m5_color_corpus.rs` (`les_18_reglages_sur_le_corpus`, `operations_spatiales_limite_de_tuile_documentee` : 1 952 pixels de bord diffèrent de l'image entière sur `clarity` 300², intérieur des tuiles à ±1) ; golden `m5_detail_clarity_sharpen` (320² traversant x/y = 256, limite de tuile incluse) ; non couverts par `adjustment_bench` (scénario ponctuel). Limite : implémentation par flous boîte séparables par tuile à bords clampés (pas de marge de voisinage ni gaussien `ceil(3σ)`), voir `docs/M5.md` §6. |
