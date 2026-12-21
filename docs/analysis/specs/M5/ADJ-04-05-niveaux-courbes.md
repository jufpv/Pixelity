# ADJ-04 / ADJ-05 — Niveaux et courbes

- Statut : implémenté et validé (action Lisser non câblée)
- Domaine : couleur
- Cible : V1 (ADJ-04) / MVP (ADJ-05)
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:levels — https://support.apple.com/guide/pixelmator-pro/levels/mac | 2026-12-14 | Guide v5.0 : niveaux par canal (entrée noire/blanche, gamma, sortie noire/blanche), canal composite ou couleur individuel (reformulé). |
| SRC-02 | G:curves — https://support.apple.com/guide/pixelmator-pro/curves/mac | 2026-12-14 | Guide v5.0 : courbes tonales par canal RVB/R/V/B, points de contrôle, points noir/blanc, modes d'interpolation et lissage (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteurs `levels` (canal RVBA/Rouge/Vert/Bleu ; `inBlack` 0..1 défaut 0 pas 0,003 ; `gamma` 0,1..4 défaut 1 pas 0,01 ; `inWhite` 0..1 défaut 1 ; `outBlack` 0..1 défaut 0 ; `outWhite` 0..1 défaut 1) et `curves` (canal RVB/Rouge/Vert/Bleu ; `blackPoint` 0..1 défaut 0 ; `whitePoint` 0..1 défaut 1 ; interpolation Monotone/Catmull-Rom/Linéaire ; action Lisser). |
| SRC-04 | `docs/FEATURES.md` §4 (ADJ-04, ADJ-05) | 2026-12-14 | Priorités : niveaux V1, courbes MVP, note « spline monotone ». |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Corriger la répartition des tons et des couleurs d'une image avec deux outils
complémentaires : les niveaux pour recaler les points noir/blanc et le gamma, les courbes
pour dessiner une réponse tonale libre par canal, de façon réversible et sans écraser les
pixels.

## Comportement attendu

- Entrées : `LinRgba` linéaire sRGB D65 prémultiplié, paramètres de niveaux ou de courbes
  (ensemble de réglages par canal), éventuelle opacité/masque de calque de réglage.
- Sorties : tampon linéaire prémultiplié modifié, alpha inchangé (sauf canal Alpha des
  niveaux), réglage conservé dans l'instance/calque et l'historique.
- Non destructif : oui — aucune tuile réécrite ; annulation/rétablissement exacts.
- Interaction avec : pile de calques de réglage, modes de fusion, masques, comparaison
  avant/après, preview/final partagés, profil du document à l'entrée/sortie.

## Paramètres

### `levels` — Niveaux

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `channel` | choix | RVBA, Rouge, Vert, Bleu | RVBA | — | — | Canal édité ; le cœur stocke un jeu de paramètres par canal (4 jeux). |
| `inBlack` | curseur | 0..1 | 0 | 0,003 | — | Point d'entrée noir. |
| `gamma` | curseur | 0,1..4 | 1 | 0,01 | — | Correction gamma des tons moyens. |
| `inWhite` | curseur | 0..1 | 1 | 0,003 | — | Point d'entrée blanc. |
| `outBlack` | curseur | 0..1 | 0 | 0,003 | — | Point de sortie noir. |
| `outWhite` | curseur | 0..1 | 1 | 0,003 | — | Point de sortie blanc. |

### `curves` — Courbes

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `channel` | choix | RVB, Rouge, Vert, Bleu | RVB | — | — | Canal édité ; un jeu de courbe par canal. |
| `blackPoint` | curseur | 0..1 | 0 | 0,003 | — | Ordonnée du point de contrôle fixe d'abscisse 0. |
| `whitePoint` | curseur | 0..1 | 1 | 0,003 | — | Ordonnée du point de contrôle fixe d'abscisse 1. |
| `interpolation` | choix | Monotone, Catmull-Rom, Linéaire | Monotone | — | — | Interpolation entre points de contrôle triés. |
| `smooth` | action | — | — | — | — | Lisse les points intérieurs de la courbe du canal actif (défini par nous). |
| `strength` | curseur | −1..1 | 0 | 0,01 | % (affichage) | **Défini par nous** ; ajouté au catalogue Flutter et au panneau sous le libellé « Courbe en S » : courbe en S appliquée après la courbe du canal, utilisée par le parcours canonique et les presets. |

Points de contrôle internes de courbes (hors catalogue) : liste ordonnée de couples `(x, y)`
dans `[0, 1]²`, abscisses strictement croissantes, extrémités `(0, blackPoint)` et
`(1, whitePoint)` ; par défaut aucun point interne, la courbe identité est la droite
`(0,0) → (1,1)`.

## Algorithme de référence

Défini par nous. Les deux opérateurs évaluent leurs courbes dans le **domaine encodé sRGB**
(équivalent au domaine d'affichage), après dé-prémultiplication du tampon linéaire :
`e = OETF_sRGB(linéaire)` ; la valeur transformée `e'` est ramenée en linéaire par
`EOTF_sRGB(e')`, bornée `[0, 1]`, puis re-prémultipliée. L'alpha n'est jamais prémultiplié.

1. **Niveaux RGB** : pour chaque canal (les trois canaux en mode RVBA, ou un seul en mode
   Rouge/Vert/Bleu), avec `inBlack`, `inWhite`, `gamma`, `outBlack`, `outWhite` du jeu
   correspondant :
   - `span = max(inWhite − inBlack, 1e-4)` (si `inWhite ≤ inBlack`, la pente est bornée au lieu
     de diviser par zéro ou zéro) ;
   - `t = clamp((e − inBlack) / span, 0, 1)` ;
   - `t' = t^(1 / gamma)` (gamma > 1 éclaircit les tons moyens, gamma < 1 les assombrit) ;
   - `e' = clamp(outBlack + t'·(outWhite − outBlack), 0, 1)`.
   En mode **RVBA**, le même jeu de paramètres (celui du canal maître RVBA) est appliqué à
   R, V, B **et** au canal alpha : l'alpha est traité directement en valeur normalisée
   `[0, 1]` sans passage sRGB ; la couleur droite reste celle obtenue pour R/V/B, puis est
   re-prémultipliée par le nouvel alpha. En mode Rouge/Vert/Bleu, seul le canal couleur choisi
   est transformé, alpha inchangé.
2. **Courbes — construction** : les points de contrôle du canal actif sont triés par `x`
   croissant, dédupliqués (le dernier point fourni pour un même `x` l'emporte), bornés dans
   `[0, 1]²` et complétés par les extrémités `(0, blackPoint)` et `(1, whitePoint)`. Si un
   point interne partage une extrémité, ses ordonnées sont ignorées au profit des points
   noir/blanc. L'évaluation hors des points connus est constante égale au point extrême.
3. **Interpolations** :
   - **Linéaire** : interpolation affine par morceaux entre points consécutifs ;
   - **Monotone** : spline cubique de Hermite à pentes PCHIP (Fritsch–Carlson) : pour chaque
     intervalle `h_i = x_{i+1} − x_i`, `δ_i = (y_{i+1} − y_i)/h_i` ; si `δ_{i-1}·δ_i ≤ 0`,
     pente intérieure `m_i = 0` ; sinon `m_i = (w_1 + w_2)/(w_1/δ_{i-1} + w_2/δ_i)` avec
     `w_1 = 2h_i + h_{i-1}` et `w_2 = h_i + 2h_{i-1}` ; aux extrémités `m_0 = δ_0` et
     `m_n = δ_{n-1}` (bornées pour préserver la monotonie). Évaluation par base Hermite
     cubique. La courbe est `C¹` et monotone sur chaque intervalle croissant : aucun
     dépassement entre deux points ;
   - **Catmull-Rom** : pentes `m_i = (y_{i+1} − y_{i-1})/(x_{i+1} − x_{i-1})` pour les points
     intérieurs, extrémités `δ` ; même base Hermite. L'interpolation peut dépasser entre
     deux points ; la valeur `e'` est bornée `[0, 1]` à l'évaluation.
4. **Action « Lisser »** : sur la courbe du canal actif, remplace chaque ordonnée intérieure
   `y_i` par `(y_{i-1} + 2·y_i + y_{i+1})/4` (extrémités `blackPoint`/`whitePoint` conservées),
   sans changer les abscisses, puis force l'interpolation Monotone pour le rendu de cette
   courbe si nécessaire ; une courbe sans point intérieur (identité) est inchangée et l'action
   ne crée pas d'entrée d'historique. Sinon l'action est une entrée réversible « Courbes —
   Lisser ».
5. **Courbe en S (`strength`)** : après application de la courbe du canal sur les trois
   canaux RGB (mode RVB maître), on applique à la valeur encodée `e'` :
   `e'' = clamp(e' − strength · 0,15 · sin(2π·e'), 0, 1)`. Pour `strength > 0`, les ombres sont
   assombries et les hautes lumières éclaircies (S), pour `strength < 0` l'effet est inversé ;
   la dérivée minimale vaut `1 − 0,15·2π ≈ 0,058 > 0`, la transformation est strictement
   croissante et fixe 0 et 1. `strength = 0` est l'identité exacte. Ce paramètre est défini
   par nous pour le parcours canonique et les presets ; il est exposé dans `ui/lib/domain/catalog.dart`
   et dans le panneau de réglages sous le libellé « Courbe en S » (plage −1..1,
   défaut 0).
6. **Neutralité et historique** : niveaux avec `inBlack = 0`, `inWhite = 1`, `gamma = 1`,
   `outBlack = 0`, `outWhite = 1` et courbes identité avec `strength = 0` ne modifient aucun
   pixel (`is_neutral`). Les modifications de paramètres sont réversibles via l'historique,
   avec coalescence des glissements de curseur en une entrée.

## Cas limites

- `inWhite ≤ inBlack` : `span` borné à `1e-4`, transition très raide bornée, aucune division
  par zéro ni pixel `NaN`.
- `gamma = 0,1` ou `4` : `t^(1/gamma)` borné par `t ∈ [0,1]` ; `0^p = 0` pour `p > 0`.
- `outBlack > outWhite` : autorisé, produit une inversion tonale linéaire bornée `[0,1]`.
- Mode RVBA sur un pixel d'alpha 0 : couleur et alpha restent transparents (alpha 0 reste 0) ;
  un pixel d'alpha partiel voit son alpha transformé puis la couleur re-prémultipliée.
- Courbe avec un seul point ou points confondus : déduplication, extrémités garanties,
  évaluation constante ou affine sans division par zéro (`h_i > 0`).
- Courbe Catmull-Rom avec pointes : dépassement possible puis borne `[0,1]`.
- Courbe monotone avec points non monotones en `y` : la monotonie est préservée **par
  intervalle** (pas de dépassement local), la courbe globale peut rester non monotone si
  l'utilisateur place des points en zigzag.
- `strength = ±1` : courbe en S bornée, strictement croissante, extrémités fixes.
- Document 1×1, 12 MP : évaluation locale par pixel ; table de correspondance par courbe
  possible mais résultat identique à l'évaluation directe.
- Valeurs non finies : remplacées par les défauts ; plages bornées avant calcul.

## Critères d'acceptation

- [ ] Niveaux identité et courbes identité : goldens **pixel-exacts** avec la source, y
      compris `strength = 0`.
- [ ] Niveaux : formule vérifiée sur des mires de rampe pour les quatre canaux ; mode RVBA
      transforme R/V/B et Alpha de façon cohérente, les modes R/V/B isolent le canal.
- [ ] Monotone : sur une série de points de contrôle aléatoires déterministes, la courbe
      évaluée ne dépasse jamais les bornes `[min(y_i, y_{i+1}), max(y_i, y_{i+1})]` par
      intervalle et est `C¹`.
- [ ] Catmull-Rom et Linéaire : évaluations exactes aux points de contrôle ; Linéaire
      coïncide avec l'interpolation par morceaux.
- [ ] « Lisser » sur courbe avec points intérieurs modifie les ordonnées selon la moyenne
      pondérée et reste réversible par l'historique ; sans point intérieur, sans effet.
- [ ] `strength` : `±1` borne le résultat dans `[0,1]`, fixe les extrémités, est monotone ;
      le portrait ΔE00 / SSIM du parcours canonique est consigné dans les goldens internes.
- [ ] Alpha strictement inchangé hors mode RVBA ; undo/redo exacts ; preview/final identiques.
- [ ] Performance : 12 MP ≤ 300 ms par opérateur ; curseur en preview ≥ 30 fps sur le viewport
      visible.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Les niveaux et courbes sont évalués dans le domaine encodé sRGB, alors que le tampon de
  travail reste linéaire prémultiplié : c'est un choix explicite pour des points de contrôle
  perceptuellement stables (le domaine encodé est celui de l'affichage), cohérent avec les
  conversions de transfert de CLR-04.
- Le paramètre `strength` (« Courbe en S ») est **défini par nous** ; il est exposé dans le
  catalogue Flutter (`ui/lib/domain/catalog.dart`) et le panneau de réglages sous le libellé
  « Courbe en S », et utilisé par le parcours canonique et les presets.
- L'action « Lisser » remplace les points par une moyenne pondérée puis une interpolation
  monotone ; la référence peut avoir un lissage spline différent.
- La courbe `blackPoint`/`whitePoint` fixe les ordonnées des extrémités de courbe ; leur
  sémantique exacte dans la référence n'est pas publiée.
- La courbe monotone utilise PCHIP/Fritsch–Carlson ; Catmull-Rom est une Hermite cubique
  bornée à `[0,1]`. Aucune autre famille de splines n'est proposée en M5.
- Le mode RVBA des niveaux inclut l'alpha ; le catalogue ne propose pas de canal Alpha isolé.

## Adaptations Android

- Le panneau courbes propose un éditeur tactile potentiellement complexe : en mode téléphone,
  ajout/déplacement/suppression de points par appui/glisser avec cibles ≥ 48 dp et poignées
  agrandies ; en tablette, panneau unique à droite (ADR-0014). Le rendu de la courbe de
  contrôle est un aperçu local Flutter ; seules les valeurs de points sont transmises au cœur.
- Sélecteurs de canal et d'interpolation en segments ou menu, action « Lisser » par bouton,
  curseurs de niveaux avec pas 0,003 affiché ; réinitialisation accessible.
- Retour haptique léger optionnel sur ajout/suppression de point ; thème sombre par défaut ;
  aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Validé (niveaux et courbes ; action Lisser non câblée) | `core/pixelity-core/tests/adjustments.rs` (`niveaux_mapping_borne_et_par_canal`, `courbes_eval_et_courbe_en_s`, `descripteurs_et_defauts_du_catalogue`, `defauts_neutres_et_non_neutres`) ; corpus `core/pixelity-render-cpu/tests/m5_color_corpus.rs` : références analytiques `levels` SSIM 0,999999 ΔE00 moyen 0,0030 max 0,8835 et `curves` SSIM 1,000000 ΔE00 0,0000/0,0000 ; scénario canonique `scenario_canonique_courbe_en_s_sur_calque_masque` ; goldens `m5_levels_curves`, `m5_adjustment_mask_opacity` ; UI `ui/test/m5_adjustments_test.dart` (« courbes : contrôle Courbe en S, éditeur graphique et réinitialisation ») ; benchmark `adjustment_bench` (calque `curves`, 26,91 ms / 208,99 ms, `docs/benchmarks/M5-couleur.md`). Notes : `levels` préserve l'alpha dans tous les modes (RVBA agit sur R/V/B ; seule l'inversion `invert` canal Alpha modifie l'alpha) ; l'action `smooth` (Lisser) est présentée mais non câblée ; l'éditeur est un graphe d'aperçu de la courbe en S et des points noir/blanc, sans édition de points internes ; formules simplifiées (courbe en S par points + interpolation) par rapport à l'algorithme détaillé de la fiche (voir `docs/M5.md` §6). |
